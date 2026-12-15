<script setup lang="ts">
/**
 * 裂隙行动（RIFT STRIKE）桌面内嵌入口。
 *
 * 复用现有网关静态托管而非再造一套窗口系统：
 *   webui/public/play/riftstrike  →  /control/play/riftstrike/
 * 游戏保持独立构建（Vite base=/control/play/riftstrike/），在本页 iframe 内运行，
 * 因此 localStorage / 全屏 / 指针锁定 / 同源平台钱包接口都与独立部署一致。
 *
 * 直接启动：路由挂载即加载游戏主菜单；顶部按钮可切换到训练场/联机并全屏。
 * 如果网关没有携带游戏产物（部署漏拷贝），这里明确报错，而不是显示白屏。
 */
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'

const { t } = useI18n()
const frame = ref<HTMLIFrameElement | null>(null)
const stage = ref<HTMLElement | null>(null)
const loading = ref(true)
const error = ref('')
const pendingLaunch = ref<'training' | 'online' | null>(null)

const controlBase = window.location.pathname.startsWith('/control') ? '/control/' : '/'
const gameRoot = `${controlBase}play/riftstrike/`
// 网关只对精确文件做静态命中，目录 `/play/riftstrike/` 会落到控制台的 SPA fallback。
// 因此 iframe 始终从 index.html 进入；游戏内部路由仍按 Vite base 正常工作。
const gameEntry = `${gameRoot}index.html`

function menuSrc(): string {
  return `${gameEntry}?screen=menu&embed=1&t=${Date.now()}`
}

// 唯一 src 真源：让 Vue 的 :src 绑定负责导航，不能再手改 iframe.src，
// 否则下一次重渲染会用旧值把深链覆盖回主菜单。
const gameSrc = ref(menuSrc())
const LAUNCH_KEY = 'riftstrike_pending_launch_v1'

function sendLaunch(mode: 'training' | 'online'): void {
  // 同源 iframe 消息负责「已加载且已登录」的即时启动；localStorage 负责
  // 「还没加载 / 还在登录」的延迟启动，避免依赖会被网关回退吞掉的查询串。
  try {
    localStorage.setItem(LAUNCH_KEY, mode)
  } catch (error) {
    /* 隐私模式：仍用内存态保证本次启动可用。 */
    console.warn('[rift-strike] 写入启动模式失败，改用内存态', error)
  }
  pendingLaunch.value = mode
  frame.value?.contentWindow?.postMessage({ type: 'rift:launch', mode }, window.location.origin)
}

function launch(mode: 'menu' | 'training' | 'online') {
  error.value = ''
  loading.value = true
  if (mode === 'menu') {
    reload()
    return
  }
  sendLaunch(mode)
  // 这里不再重载 iframe：已经加载好的游戏会直接收到 postMessage；
  // 若还没加载，onFrameLoad 会补发并关闭加载遮罩。
  if (frame.value) loading.value = false
}

function onFrameLoad(): void {
  loading.value = false
  if (pendingLaunch.value) {
    const mode = pendingLaunch.value
    pendingLaunch.value = null
    frame.value?.contentWindow?.postMessage({ type: 'rift:launch', mode }, window.location.origin)
  }
}

function reload() {
  error.value = ''
  loading.value = true
  pendingLaunch.value = null
  try {
    localStorage.removeItem(LAUNCH_KEY)
  } catch (error) {
    /* 隐私模式：清理失败不影响本次重载。 */
    console.warn('[rift-strike] 清理启动模式失败', error)
  }
  gameSrc.value = menuSrc()
}

function openWindow() {
  window.open(gameSrc.value, '_blank', 'noopener,noreferrer')
}

async function toggleFullscreen() {
  if (!stage.value) return
  try {
    if (document.fullscreenElement) await document.exitFullscreen()
    else await stage.value.requestFullscreen()
  } catch (error) {
    /* 浏览器/壳拒绝全屏时保持内嵌，不伪装成功 */
    console.warn('[rift-strike] 全屏切换被拒绝，保持内嵌', error)
  }
}

onMounted(async () => {
  // 网关对缺失路径会做 SPA fallback 返回控制台 index.html（200），
  // 所以不能只看 HTTP 状态；用标题识别游戏产物是否真的部署到了该目录。
  try {
    const probe = await fetch(gameEntry, { cache: 'no-store' })
    const html = await probe.text()
    if (!probe.ok || !html.includes('裂隙行动')) {
      error.value = t('riftstrike.missing')
      loading.value = false
    }
  } catch {
    error.value = t('riftstrike.missing')
    loading.value = false
  }
})
</script>

<template>
  <main class="rift-embed">
    <header class="rift-embed__bar">
      <div class="rift-embed__identity">
        <span class="rift-embed__mark">R</span>
        <div>
          <h1>{{ t('riftstrike.title') }}</h1>
          <p>{{ t('riftstrike.subtitle') }}</p>
        </div>
      </div>
      <div class="rift-embed__actions">
        <button class="btn btn--primary" type="button" @click="launch('training')">
          <Icon name="play" :size="15" />{{ t('riftstrike.training') }}
        </button>
        <button class="btn" type="button" @click="launch('online')">
          <Icon name="user" :size="15" />{{ t('riftstrike.online') }}
        </button>
        <button class="btn btn--ghost" type="button" :title="t('riftstrike.reload')" @click="reload">
          <Icon name="refresh" :size="15" />
        </button>
        <button class="btn btn--ghost" type="button" :title="t('riftstrike.openWindow')" @click="openWindow">
          <Icon name="externalLink" :size="15" />
        </button>
        <button class="btn btn--ghost" type="button" :title="t('riftstrike.fullscreen')" @click="toggleFullscreen">
          <Icon name="expand" :size="15" />
        </button>
      </div>
    </header>

    <section ref="stage" class="rift-embed__stage">
      <div v-if="error" class="rift-embed__error" role="alert">
        <Icon name="alertTriangle" :size="28" />
        <p>{{ error }}</p>
        <button class="btn" type="button" @click="reload">{{ t('riftstrike.retry') }}</button>
      </div>
      <template v-else>
        <iframe
          ref="frame"
          class="rift-embed__frame"
          :src="gameSrc"
          :title="t('riftstrike.title')"
          allow="fullscreen; pointer-lock; autoplay; gamepad; clipboard-write"
          allowfullscreen
          @load="onFrameLoad"
        />
        <div v-if="loading" class="rift-embed__loading" role="status">
          <span class="rift-embed__spinner" />
          {{ t('riftstrike.loading') }}
        </div>
      </template>
    </section>

    <footer class="rift-embed__foot">
      <span>{{ t('riftstrike.embedNote') }}</span>
      <span class="rift-embed__path">{{ gameRoot }}</span>
    </footer>
  </main>
</template>

<style scoped>
.rift-embed {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  background: var(--bg);
  color: var(--text);
}
.rift-embed__bar {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
  align-items: center;
  justify-content: space-between;
  padding: var(--sp-3) var(--sp-4);
  border-bottom: 1px solid var(--hairline);
  background: var(--card);
}
.rift-embed__identity { display: flex; align-items: center; gap: var(--sp-3); min-width: 0; }
.rift-embed__identity h1 { margin: 0; font-size: var(--fs-md); line-height: 1.2; }
.rift-embed__identity p { margin: 2px 0 0; font-size: var(--fs-2xs); color: var(--text-dim); }
.rift-embed__mark {
  display: grid;
  place-items: center;
  width: 34px;
  height: 34px;
  border-radius: var(--radius-md);
  font-weight: 900;
  color: var(--accent-foreground);
  background: linear-gradient(135deg, var(--accent), color-mix(in srgb, var(--accent) 55%, var(--bg)));
  box-shadow: 0 0 18px color-mix(in srgb, var(--accent) 35%, transparent);
}
.rift-embed__actions { display: flex; flex-wrap: wrap; gap: var(--sp-2); align-items: center; }
.rift-embed__stage {
  position: relative;
  flex: 1;
  min-height: 420px;
  margin: var(--sp-3);
  overflow: hidden;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-card);
  background: var(--bg);
}
.rift-embed__stage:fullscreen { margin: 0; border: 0; border-radius: 0; }
.rift-embed__frame { width: 100%; height: 100%; border: 0; display: block; background: var(--bg); }
.rift-embed__loading,
.rift-embed__error {
  position: absolute;
  inset: 0;
  display: grid;
  place-content: center;
  justify-items: center;
  gap: var(--sp-3);
  padding: var(--sp-5);
  text-align: center;
  color: var(--text-muted);
  background: color-mix(in srgb, var(--bg) 82%, transparent);
}
.rift-embed__error { color: var(--text); }
.rift-embed__error p { max-width: 560px; margin: 0; line-height: 1.6; }
.rift-embed__spinner {
  width: 28px;
  height: 28px;
  border: 2px solid color-mix(in srgb, var(--accent) 25%, transparent);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: rift-spin var(--dur-ambient-900) linear infinite;
}
.rift-embed__foot {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  justify-content: space-between;
  padding: 0 18px 10px;
  font-size: var(--fs-2xs);
  color: var(--text-dim);
}
.rift-embed__path { font-family: var(--font-mono); opacity: 0.72; }
@keyframes rift-spin { to { transform: rotate(360deg); } }
@media (max-width: 768px) {
  .rift-embed__stage { margin: var(--sp-2); min-height: 360px; }
  .rift-embed__foot { display: none; }
}
</style>
