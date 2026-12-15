<template>
  <div class="control-stage games-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('games.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('games.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <button class="btn btn--ghost" @click="load">
          <Icon name="refresh" :size="16" /><span>{{ t('games.refresh') }}</span>
        </button>
      </div>
    </header>

    <!-- 内置完整游戏：与 RPC 小游戏不同，它由独立 Three.js 构建 + 同源静态托管 -->
    <section class="games-rift" aria-labelledby="games-rift-title">
      <div class="games-rift__copy">
        <span class="games-rift__badge">{{ t('riftstrike.badge') }}</span>
        <h2 id="games-rift-title">{{ t('riftstrike.featureTitle') }}</h2>
        <p>{{ t('riftstrike.featureDesc') }}</p>
        <div class="games-rift__tags">
          <span>{{ t('riftstrike.tag3d') }}</span>
          <span>{{ t('riftstrike.tagMaps') }}</span>
          <span>{{ t('riftstrike.tagEconomy') }}</span>
        </div>
      </div>
      <div class="games-rift__actions">
        <button class="btn btn--primary" type="button" @click="router.push('/riftstrike')">
          <Icon name="play" :size="16" />{{ t('riftstrike.launch') }}
        </button>
        <small>{{ t('riftstrike.launchHint') }}</small>
      </div>
    </section>

    <!-- 统一错误态组件（含重试），不再自绘一条 error 条 -->
    <ErrorState v-if="error" :message="error" :on-retry="load" />

    <!-- 能力健康度（plans.capabilities → 透明统计） -->
    <section v-if="stats" class="games-health">
      <div class="games-health__title">{{ t('games.health.title') }}</div>
      <div class="games-health__row">
        <i18n-t keypath="games.health.implemented" tag="span" class="games-health__pill">
          <template #done><b>{{ stats.implemented }}</b></template>
          <template #total>{{ stats.total }}</template>
        </i18n-t>
        <span class="games-health__pill games-health__pill--real">{{ t('games.health.real', { n: stats.real }) }}</span>
        <span class="games-health__pill games-health__pill--partial">{{ t('games.health.partial', { n: stats.partial }) }}</span>
        <span class="games-health__pill games-health__pill--narrative">{{ t('games.health.narrative', { n: stats.narrative }) }}</span>
      </div>
      <div v-if="narrative.length" class="games-health__narrative">
        {{ t('games.health.planned') }}
        <span v-for="id in narrative" :key="id" class="games-health__tag">{{ id }}</span>
      </div>
    </section>

    <section class="games-grid">
      <div v-for="g in games" :key="g.id" class="games-card">
        <div class="games-card__head">
          <Icon name="play" :size="16" />
          <strong>{{ g.name }}</strong>
          <span class="games-card__controls">{{ g.controls }}</span>
        </div>
        <div class="games-card__body">
          <input
            v-model="inputs[g.id]"
            class="games-card__input"
            :placeholder="g.id === 'tictactoe' ? t('games.placeholder.board') : t('games.placeholder.moves')"
          />
          <button class="btn btn--primary" :disabled="busy === g.id" @click="play(g.id)">
            {{ busy === g.id ? t('games.running') : t('games.run') }}
          </button>
        </div>
        <pre v-if="results[g.id]" class="games-card__render">{{ results[g.id] }}</pre>
      </div>
    </section>

    <section v-if="!error && games.length === 0 && loading" class="games-empty">
      <Icon name="info" :size="16" /><span>{{ t('games.loading') }}</span>
    </section>
    <section v-else-if="!error && games.length === 0" class="games-empty">
      <Icon name="info" :size="16" /><span>{{ t('games.empty') }}</span>
    </section>
  </div>
</template>

<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import ErrorState from '@/components/ErrorState.vue'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'

const { t } = useI18n()
const router = useRouter()
const rpc = useRpcStore()

interface GameInfo { id: string; name: string; controls: string; status: string }
interface GamesListResult { total: number; games: GameInfo[] }
interface GamePlayResult { ok: boolean; game: string; moves: string[]; render?: string; error?: string }
interface CapabilityStats { total: number; real: number; partial: number; implemented: number; narrative: number }
interface CapabilitiesPayload { stats: CapabilityStats; narrativeIds?: string[] }

const games = ref<GameInfo[]>([])
const stats = ref<CapabilityStats | null>(null)
const narrative = ref<string[]>([])
const error = ref('')
const loading = ref(false)
const busy = ref('')
const inputs = ref<Record<string, string>>({ tictactoe: '0 3 1 4 2', '2048': 'left up left', snake: 'up left down' })
const results = ref<Record<string, string>>({})

async function load() {
  error.value = ''
  // 「加载中」必须是一个**会结束**的状态：此前空清单与「加载中」共用同一段文案，
  // 请求成功但返回 0 条时，界面会永远停在「加载中…」——对用户是假的进度承诺。
  loading.value = true
  try {
    const g = await rpc.call<GamesListResult>('games.list', {})
    games.value = g.games ?? []
    if (rpc.supportsMethod('plans.capabilities')) {
      const c = await rpc.call<CapabilitiesPayload>('plans.capabilities', {})
      stats.value = c.stats ?? null
      narrative.value = c.narrativeIds ?? []
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

async function play(gameId: string) {
  busy.value = gameId
  error.value = ''
  try {
    const moves = (inputs.value[gameId] ?? '').trim().split(/\s+/).filter(Boolean)
    const r = await rpc.call<GamePlayResult>('games.play', { game: gameId, moves })
    results.value[gameId] = r.ok ? (r.render ?? '') : (r.error ?? t('games.playFailed'))
  } catch (e) {
    results.value[gameId] = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = ''
  }
}

onMounted(load)
</script>

<style scoped>
.games-stage { padding: 24px 28px; max-width: 1100px; margin: 0 auto; }
.games-rift {
  display: flex;
  flex-wrap: wrap;
  gap: 18px;
  align-items: center;
  justify-content: space-between;
  margin-top: var(--sp-4);
  padding: 20px;
  border: 1px solid color-mix(in srgb, var(--accent) 28%, var(--hairline));
  border-radius: var(--radius-card);
  background:
    radial-gradient(circle at 88% 20%, color-mix(in srgb, var(--accent) 18%, transparent), transparent 38%),
    linear-gradient(135deg, color-mix(in srgb, var(--accent) 9%, var(--card)), var(--card));
}
.games-rift__copy { max-width: 720px; }
.games-rift__badge { font-size: var(--fs-2xs); letter-spacing: 0.18em; color: var(--accent); }
.games-rift h2 { margin: var(--sp-1) 0 var(--sp-2); font-size: var(--fs-lg); }
.games-rift p { margin: 0; color: var(--text-muted); font-size: var(--fs-xs); line-height: 1.6; }
.games-rift__tags { display: flex; flex-wrap: wrap; gap: var(--sp-2); margin-top: var(--sp-3); }
.games-rift__tags span {
  padding: 3px 8px;
  border: 1px solid var(--hairline);
  border-radius: 999px;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}
.games-rift__actions { display: grid; gap: var(--sp-2); justify-items: end; }
.games-rift__actions small { color: var(--text-dim); font-size: var(--fs-2xs); }
.games-health { margin-top: var(--sp-4); padding: var(--sp-3) var(--sp-4); background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); }
.games-health__title { font-size: var(--fs-xs); font-weight: 600; margin-bottom: var(--sp-2); }
.games-health__row { display: flex; flex-wrap: wrap; gap: var(--sp-2); }
.games-health__pill { padding: var(--sp-1) var(--sp-3); border-radius: 999px; background: color-mix(in srgb, var(--text) 8%, var(--card)); font-size: var(--fs-xs); }
.games-health__pill--real { color: var(--accent); }
.games-health__pill--partial { color: var(--accent-secondary); }
.games-health__pill--narrative { color: var(--text-dim); }
.games-health__narrative { margin-top: var(--sp-2); font-size: var(--fs-xs); color: var(--text-dim); }
.games-health__tag { display: inline-block; margin: 0 var(--sp-2) var(--sp-1) 0; padding: 2px 8px; border: 1px solid var(--hairline); border-radius: 999px; }
.games-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(280px, 1fr)); gap: var(--sp-4); margin-top: var(--sp-4); }
.games-card { background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); padding: var(--sp-4); }
.games-card__head { display: flex; align-items: center; gap: var(--sp-2); margin-bottom: var(--sp-3); }
.games-card__controls { margin-left: auto; font-size: var(--fs-2xs); color: var(--text-dim); }
.games-card__body { display: flex; gap: var(--sp-2); }
.games-card__input { flex: 1; min-width: 0; padding: var(--sp-2) var(--sp-3); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); background: var(--bg); color: var(--text); font-family: var(--font-mono); font-size: var(--fs-xs); }
.games-card__render { margin: var(--sp-3) 0 0; padding: var(--sp-3); border-radius: var(--radius-sm); background: color-mix(in srgb, var(--bg) 80%, var(--card)); border: 1px solid var(--hairline); font-family: var(--font-mono); font-size: var(--fs-xs); white-space: pre-wrap; }
.games-empty { margin-top: var(--sp-4); display: flex; gap: var(--sp-2); align-items: center; color: var(--text-dim); font-size: var(--fs-xs); }
</style>
