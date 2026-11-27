<script setup lang="ts">
import { computed, onMounted, ref, onBeforeUnmount } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { useRequest } from '@/composables/useRequest'
import { staticAssetUrl } from '@/utils/staticAsset'
import { markSplashRanThisBoot, markSplashSeen } from '@/components/boot/bootSequence'

// 品牌母版：量子粒子标 + 横排字标。只缩放，不重绘、不改色。
const splashMarkUrl = staticAssetUrl('brand/quantum/quantum-medium-dark-256.png')
const splashWordmarkUrl = staticAssetUrl('brand/marguerite-logo-horizontal-dark.svg')

const router = useRouter()
const { t } = useI18n()

// Runtime version from the same `status` RPC the overview uses; degrades to a
// generic tagline when the gateway is unreachable (never a hard-coded version).
const { data: splashStatus } = useRequest<{ version?: string }>(
  'status',
  undefined,
  { errorLabel: 'Splash status unavailable', toastOnError: false },
)
const versionLine = computed<string>(() =>
  splashStatus.value?.version ? `v${splashStatus.value.version}` : 'agent workspace',
)
const entering = ref(false)
const bgOpacity = ref(1)
const bgBlur = ref(0)
const logoOpacity = ref(0)
const inputOpacity = ref(0)
const progress = ref(0)
const nowTime = ref('')
// Frosted-glass cue: the boot background fades to light frosted glass the moment
// the boot music starts playing.
const frostOn = ref(false)
// Boot audio is an original CC0 program-synthesized track (public/music/dusk-pad),
// never redistributed copyrighted media. See music workbench release hygiene.
const BOOT_AUDIO = '/boot/boot.mp3'
// 启动动画背景视频。
//
// 2026-10-22 第二轮（真机反馈"视频没有播放"）：
// 用户提供的 `bg-v2.mp4` 编码是 **HEVC / H.265（hvc1）**，而 WebView2（Chromium 内核）
// **默认不含 HEVC 解码器**（专利许可原因，依赖系统 HEVC 扩展 + 硬件解码）。
// 实测后果：`<video>` 立刻触发 error → `videoOk=false` → 视频永不显示，
// 用户只看到极光和字幕 —— 正是"没有播放就直接显示字幕"。
//
// 修复：用 ffmpeg 转出两份**所有 Chromium 都能解**的格式，按优先级排列：
//   · `bg-v2-h264.mp4` — H.264 Main / yuv420p / faststart（最高兼容性，主选）
//   · `bg-v2.webm`     — VP9（Chromium 原生支持，体积更小）
// 用 <source> 多源而不是单个 src：浏览器按顺序挑第一个能解的，
// 两个都失败才触发 video 的 error → 回退极光。
//
// 顺带说明为什么不再引用 `/boot/splash-cyber.mp4`：那个文件**从来不存在**
// （注释自承 personal-use 未随包分发），等于启动动画一直没有视频。
const BG_VIDEO_SOURCES = [
  { src: '/splash/bg-v2-h264.mp4', type: 'video/mp4; codecs=avc1.4D401F' },
  { src: '/splash/bg-v2.webm', type: 'video/webm; codecs=vp9' },
]
// The optional background video (personal-use Hero footage, NOT shipped) renders
// only if it actually loads; otherwise the token-tinted aurora is the background.
const videoOk = ref(false)
/**
 * 自动进入的定时器。
 *
 * 2026-11-02 收口：与 BootOrchestra 合并成「一条首启门控」后，总预算被压到
 * **3 秒**（2.0s 自动进入 + 0.6s 淡出转场 = 2.6s，再给 ChatView 懒加载留 0.4s）。
 * 旧值 10s 是首启被拦截
 * 十余秒的主要来源；10s 也就再看不到 30s 背景视频的后段了 —— 取舍是
 * 「先能用」优先，跳过按钮与点击/Esc 仍然随时可用。
 *
 * 反向也重要：**视频没播出来时不该让用户干等**。所以在 onVideoError 里把
 * 等待缩到 1.5s（+0.6s 转场 = 2.1s），盯着极光是纯损失。
 */
let autoEnterTimer: number | null = null
/**
 * 是否已经因为"视频全源失败"而缩短过等待。
 *
 * 为什么必须有这个标记（实测到的真缺陷）：`<source>` 的 error 可能在
 * `onMounted` **执行到末尾之前**就触发（浏览器解 source 是异步的，但可能在
 * 同步微任务里就失败）。此时 `onVideoError` 先把定时器缩到 1.5s，
 * 紧接着 `onMounted` 末尾的 `scheduleAutoEnter(AUTO_ENTER_MS)` 又把它**覆盖回 2.3s** ——
 * 缩短形同虚设。测试 "视频全源失败时缩短自动进入等待" 正是抓这个。
 */
let autoEnterShrunk = false
const AUTO_ENTER_MS = 2_000
const AUTO_ENTER_NO_VIDEO_MS = 1_500

function scheduleAutoEnter(ms: number) {
  if (autoEnterTimer !== null) clearTimeout(autoEnterTimer)
  autoEnterTimer = window.setTimeout(enter, ms)
}

function onVideoReady() {
  videoOk.value = true
}
function onVideoError() {
  videoOk.value = false
  // 所有候选源都解不开时不干等：缩短自动进入时间，并记住"已缩短"，
  // 避免 onMounted 末尾的默认调度把它覆盖回去。
  autoEnterShrunk = true
  scheduleAutoEnter(AUTO_ENTER_NO_VIDEO_MS)
}
const audioCtx: { value: AudioContext | null } = { value: null }
const audioEl: { value: HTMLAudioElement | null } = { value: null }
const rafId: { value: number | null } = { value: null }
const analyser: { value: AnalyserNode | null } = { value: null }
const waveform = ref<number[]>(new Array(64).fill(0))

let clockTimer: number | null = null

function tickClock() {
  const d = new Date()
  const hh = String(d.getHours()).padStart(2, '0')
  const mm = String(d.getMinutes()).padStart(2, '0')
  const ss = String(d.getSeconds()).padStart(2, '0')
  nowTime.value = `${hh}:${mm}:${ss}`
}

function tickWaveform() {
  if (analyser.value) {
    const buf = new Uint8Array(analyser.value.frequencyBinCount)
    analyser.value.getByteFrequencyData(buf)
    const n = 64
    const step = Math.floor(buf.length / n)
    const arr: number[] = []
    for (let i = 0; i < n; i++) arr.push(buf[i * step] / 255)
    waveform.value = arr
  }
  rafId.value = requestAnimationFrame(tickWaveform)
}

function enter() {
  if (entering.value) return
  entering.value = true
  // Fade out audio
  if (audioEl.value) {
    const a = audioEl.value
    const fade = setInterval(() => {
      a.volume = Math.max(0, a.volume - 0.05)
      if (a.volume <= 0.01) { a.pause(); clearInterval(fade) }
    }, 50)
  }
  setTimeout(() => router.replace('/chat'), 600)
}

/**
 * Esc 跳过（AC4）。
 *
 * 为什么必须有键盘出口：窗口是 `decorations: false`，标题栏由 webui 自绘
 * （`TitleBarControls`），而启动动画期间外壳被隐藏 ⇒ **没有任何关闭/拖动按钮**。
 * 如果此时程序卡住，只有键盘出口能让用户脱身。这条不是"锦上添花"，
 * 是这套"覆盖整个壳"设计的必要安全阀。
 */
function onKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.preventDefault()
    enter()
  }
}

/**
 * 启动动画期间隐藏外壳（侧栏 / 顶栏 / 侧栏拖柄），实现"覆盖整个壳"（G1）。
 *
 * 为什么用 `html[data-splash]` + CSS 而不是在 App.vue 写 `v-if`：
 *   · App.vue 的 sidebar/topbar 是多根模板的顶层节点，加 v-if 要改结构；
 *   · 更关键的是**有其它代码依赖这些 DOM 存在**（布局测量、快捷键作用域等），
 *     直接不渲染会让它们拿到 null。用 CSS `display:none` 保留 DOM，
 *     同时元素**不可聚焦、不进无障碍树**——正是这里要的语义。
 */
function showSplashChrome() {
  document.documentElement.dataset.splash = '1'
  window.addEventListener('keydown', onKeydown)
}
function hideSplashChrome() {
  delete document.documentElement.dataset.splash
  window.removeEventListener('keydown', onKeydown)
}

onMounted(async () => {
  // 首启门控记账：本 boot 已播（同一次启动里 BootOrchestra 不再叠加）+
  // 持久「看过」标记（下一次启动直接进入工作区）。标记在挂载即写，
  // 即使用户中途关掉应用，也算首启已完成 —— 启动层不值得再拦第二次。
  markSplashSeen()
  markSplashRanThisBoot()
  // 预热目标路由的懒加载块：否则 router.replace('/chat') 要等 ChatView chunk
  // 下载/transform 完才改 URL，启动页实际停留会从 2.6s 拉长到 4s+（dev 实测）。
  void import('@/views/ChatView.vue')
  showSplashChrome()
  clockTimer = window.setInterval(tickClock, 1000)
  tickClock()

  // 3s 预算内的紧凑序列：logo 200ms → 音频 700ms → 背景过渡 800ms（1.4s 完成）
  // → 输入提示 1400ms → 2300ms 自动进入 → 2900ms 完成转场。
  setTimeout(() => { logoOpacity.value = 1 }, 200)

  setTimeout(async () => {
    try {
      const el = new Audio(BOOT_AUDIO)
      el.loop = true
      el.volume = 0
      audioEl.value = el
      await el.play()
      // Fade the whole boot background to light frosted glass now that music plays.
      frostOn.value = true
      // Ramp volume to 0.3
      const ramp = setInterval(() => {
        el.volume = Math.min(0.3, el.volume + 0.03)
        if (el.volume >= 0.3) clearInterval(ramp)
      }, 60)

      // Wire up visualizer
      const ctx = new AudioContext()
      const src = ctx.createMediaElementSource(el)
      const an = ctx.createAnalyser()
      an.fftSize = 256
      src.connect(an)
      an.connect(ctx.destination)
      analyser.value = an
      tickWaveform()
    } catch {
      // Autoplay blocked — silent splash still works
    }
  }, 700)

  // Fallback: even if audio is autoplay-blocked/missing, the frosted-glass aurora
  // still activates with the visual transition so the splash never looks unlit.
  setTimeout(() => {
    frostOn.value = true
  }, 800)

  // Background transition: 100% -> 70%, blur 0 -> 2px over 1.4s.
  //
  // 2026-10-22：原值是 100% -> 25% + blur 18px。视频换成 bg-v2.mp4 之后，
  // 那组终值会把视频糊成一片几乎看不见的背景（18px 模糊 + 25% 透明度），
  // 与"把视频作为启动动画"的诉求相反。改为轻度过场：视频清晰可见，
  // 中央品牌字仍可读（顶部/底部渐变压暗提供了对比度）。
  // 2026-11-02：3s 预算下过渡从 3000ms 压到 1400ms（800ms 开始，2.2s 完成）。
  setTimeout(() => {
    const start = performance.now()
    const dur = 1400
    const step = (t: number) => {
      const p = Math.min(1, (t - start) / dur)
      bgOpacity.value = 1 - 0.3 * p
      bgBlur.value = 2 * p
      progress.value = p * 100
      if (p < 1) requestAnimationFrame(step)
    }
    requestAnimationFrame(step)
  }, 800)

  setTimeout(() => { inputOpacity.value = 1 }, 1_400)

  // 自动进入（可被 onVideoError 缩短，见 scheduleAutoEnter）。
  // 若视频已经全源失败（autoEnterShrunk），不要覆盖成默认的 2.3s。
  if (!autoEnterShrunk) scheduleAutoEnter(AUTO_ENTER_MS)
})

onBeforeUnmount(() => {
  hideSplashChrome()
  if (autoEnterTimer !== null) clearTimeout(autoEnterTimer)
  if (clockTimer) clearInterval(clockTimer)
  if (rafId.value) cancelAnimationFrame(rafId.value)
  if (audioEl.value) { audioEl.value.pause(); audioEl.value = null }
  if (audioCtx.value) audioCtx.value.close().catch(() => {})
})
</script>

<template>
  <div class="splash-root" @click="enter">
    <!-- Optional background video: personal-use Hero footage is NOT shipped, so it
         renders only when the file actually loads; the aurora below is the
         always-present fallback (v-if hides a 404 <video> so there is no broken box). -->
    <video
      v-show="videoOk"
      class="splash-bg"
      autoplay
      muted
      loop
      playsinline
      preload="auto"
      :style="{ opacity: bgOpacity, filter: `blur(${bgBlur}px) saturate(.62) hue-rotate(105deg) brightness(.70)` }"
      @loadeddata="onVideoReady"
      @canplay="onVideoReady"
      @error="onVideoError"
    >
      <!-- 多源按兼容性排序：H.264（WebView2/所有 Chromium 必解）→ VP9/WebM。
           全部失败才回退极光。
           ⚠️ HTML 陷阱：用多个 <source> 时，**全部候选失败不会触发 <video> 的
           error 事件**（video 元素只把 networkState 置为 NETWORK_NO_SOURCE）。
           所以回退判据必须挂在**最后一个 source** 上 —— 只挂 video@error 会永远收不到，
           表现就是"视频区一片空白且永不回退"。 -->
      <source
        v-for="(s, i) in BG_VIDEO_SOURCES"
        :key="s.src"
        :src="s.src"
        :type="s.type"
        @error="i === BG_VIDEO_SOURCES.length - 1 ? onVideoError() : undefined"
      />
    </video>

    <!-- Hero-MV aurora: drifting token-tinted blobs + god-ray sweep. Purely
         decorative and token-coloured so it degrades gracefully when bg.mp4 is
         missing and carries no colour literals (CI colour guard). -->
    <div class="splash-aurora" :class="{ 'splash-aurora--on': frostOn }">
      <span class="aurora-blob aurora-blob--a"></span>
      <span class="aurora-blob aurora-blob--b"></span>
      <span class="aurora-blob aurora-blob--c"></span>
      <div class="splash-rays"></div>
    </div>

    <!-- Light frosted-glass veil: fades in as the boot music starts. -->
    <div class="splash-frost" :class="{ 'splash-frost--on': frostOn }"></div>

    <!-- Dark gradient overlays -->
    <div class="splash-top-grad"></div>
    <div class="splash-bottom-grad"></div>

    <!-- 跳过按钮（右上角，透明底）。
         这是启动动画期间**唯一的显式出口**：窗口 decoratons:false、外壳被隐藏，
         若没有它，用户只能等 6 秒自动进入。键盘可达（真实 <button> 语义），
         并配 Esc（见 onKeydown）。视觉上刻意低调：默认近乎透明，仅在
         hover / focus-visible 时浮现，避免抢走视频的注意力。 -->
    <button
      type="button"
      class="splash-skip"
      data-testid="splash-skip"
      :aria-label="t('splashPage.skipAria')"
      @click.stop="enter"
    >
      {{ t('splashPage.skipLabel') }}
    </button>

    <!-- HUD: top-left -->
    <div class="hud hud-tl">
      <div class="hud-title">MARGUERITE</div>
      <div class="hud-sub">{{ versionLine }}</div>
    </div>

    <!-- HUD: top-right -->
    <div class="hud hud-tr">
      <div class="hud-time">{{ nowTime }}</div>
      <div class="hud-bpm">LOCAL CORE</div>
      <div class="hud-progress">
        <div class="hud-progress-bar" :style="{ width: progress + '%' }"></div>
      </div>
    </div>

    <!-- HUD: bottom-left -->
    <div class="hud hud-bl">
      <div class="hud-lr">
        <span>L</span><div class="lr-bar"></div><div class="lr-bar"></div><span>R</span>
      </div>
      <div class="hud-sessions">SIX AGENTS · ONE CORE</div>
    </div>

    <!-- HUD: bottom-right -->
    <div class="hud hud-br">
      <div class="hud-dolby">LOCAL-FIRST RUNTIME</div>
      <div class="hud-flight">RUST CORE · SIX AGENTS</div>
    </div>

    <!-- Center: 徽记 + 字幕。
         品牌母版直接落在星野上，不再套圆角承载板；可读性由整屏上下渐变压暗
         和字幕自身的轻微文字阴影保证。 -->
    <div class="splash-center" :style="{ opacity: logoOpacity }">
      <img class="splash-mark" :src="splashMarkUrl" alt="" aria-hidden="true" />
      <img class="splash-wordmark" :src="splashWordmarkUrl" alt="Marguerite" width="300" height="70" />
      <div class="splash-tagline">{{ t('splashPage.tagline') }}</div>
      <div class="splash-input" :style="{ opacity: inputOpacity }">
        {{ t('splashPage.inputHint') }}
      </div>
    </div>

    <!-- Bottom waveform -->
    <div class="splash-wave">
      <div
        v-for="(v, i) in waveform"
        :key="i"
        class="wave-bar"
        :style="{ height: Math.max(2, v * 48) + 'px' }"
      ></div>
    </div>
  </div>
</template>

<style scoped>
.splash-root {
  position: fixed;
  inset: 0;
  /* 启动页是品牌舞台，固定墨色底，避免浅色主题下视频/字标失去对比。 */
  --bg-surface: var(--brand-ink);
  --bg: var(--brand-ink);
  --text: var(--brand-mark-fg);
  --text-muted: color-mix(in srgb, var(--brand-mark-fg) 72%, transparent);
  --text-dim: color-mix(in srgb, var(--brand-mark-fg) 55%, transparent);
  background: var(--brand-ink);
  overflow: hidden;
  cursor: pointer;
  font-family: 'JetBrains Mono', 'SF Mono', Consolas, monospace;
  color: var(--text);
  user-select: none;
}

.splash-bg {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
  transition: opacity var(--dur-fast) linear;
}

.splash-top-grad {
  position: absolute;
  top: 0; left: 0; right: 0;
  height: 25%;
  background: linear-gradient(to bottom, color-mix(in srgb, var(--bg-surface) 80%, transparent), transparent);
}
.splash-bottom-grad {
  position: absolute;
  bottom: 0; left: 0; right: 0;
  height: 25%;
  background: linear-gradient(to top, color-mix(in srgb, var(--bg-surface) 85%, transparent), transparent);
}

/* ---- Hero-MV aurora + god-rays ------------------------------------------ */
.splash-aurora {
  position: absolute;
  inset: -10%;
  filter: blur(60px);
  opacity: 0;
  transition: opacity var(--dur-slow) var(--ease-standard);
  z-index: 1;
}
.splash-aurora--on {
  opacity: 0.6;
}
.aurora-blob {
  position: absolute;
  width: 46vmax;
  height: 46vmax;
  border-radius: 50%;
  mix-blend-mode: screen;
  animation: splash-drift var(--dur-ambient-26000) var(--ease-standard) infinite alternate;
}
.aurora-blob--a {
  top: -8%; left: -6%;
  background: radial-gradient(circle at 50% 50%,
    color-mix(in srgb, var(--accent) 70%, transparent), transparent 70%);
}
.aurora-blob--b {
  bottom: -12%; right: -8%;
  background: radial-gradient(circle at 50% 50%,
    color-mix(in srgb, var(--bloom-accent, var(--accent)) 60%, transparent), transparent 70%);
  animation: splash-drift calc(var(--dur-pulse) * 17.8) var(--ease-standard) infinite alternate-reverse;
}
.aurora-blob--c {
  top: 30%; left: 35%;
  background: radial-gradient(circle at 50% 50%,
    color-mix(in srgb, var(--accent-secondary, var(--text-dim)) 55%, transparent), transparent 70%);
  animation: splash-drift calc(var(--dur-pulse) * 21.1) var(--ease-standard) infinite alternate;
}
@keyframes splash-drift {
  0% { transform: translate3d(0, 0, 0) scale(1); }
  50% { transform: translate3d(4vmax, -3vmax, 0) scale(1.12); }
  100% { transform: translate3d(-3vmax, 4vmax, 0) scale(0.96); }
}
.splash-rays {
  position: absolute;
  inset: 0;
  background: conic-gradient(from 210deg at 50% -10%,
    transparent 0deg,
    color-mix(in srgb, var(--accent) 22%, transparent) 18deg,
    transparent 40deg,
    color-mix(in srgb, var(--accent) 16%, transparent) 70deg,
    transparent 96deg,
    color-mix(in srgb, var(--bloom-accent, var(--accent)) 20%, transparent) 130deg,
    transparent 160deg,
    transparent 360deg);
  animation: splash-rays-spin var(--dur-ambient-60000) linear infinite;
  opacity: 0.7;
}
@keyframes splash-rays-spin {
  to { transform: rotate(360deg); }
}

/* ---- Light frosted-glass veil (boot) ----------------------------------- */
.splash-frost {
  position: absolute;
  inset: 0;
  z-index: 1;
  opacity: 0;
  pointer-events: none;
  background: color-mix(in srgb, var(--bg-surface) 55%, transparent);
  backdrop-filter: blur(14px);
  -webkit-backdrop-filter: blur(14px);
  transition: opacity var(--dur-slow) var(--ease-standard),
    backdrop-filter var(--dur-slow) var(--ease-standard),
    -webkit-backdrop-filter var(--dur-slow) var(--ease-standard);
}
.splash-frost--on {
  opacity: 1;
}
@media (prefers-reduced-transparency: reduce) {
  .splash-frost {
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }
}
@media (prefers-reduced-motion: reduce) {
  .aurora-blob, .splash-rays { animation: none; }
}

.hud {
  position: absolute;
  font-size: var(--fs-2xs);
  letter-spacing: 0.15em;
  color: color-mix(in srgb, var(--text) 70%, transparent);
  text-transform: uppercase;
  z-index: 2;
}
.hud-tl { top: 28px; left: 32px; }
/* 顶右 HUD 让位给跳过按钮（按钮占 20..48 的高度带），否则两者会重叠。 */
.hud-tr { top: 64px; right: 32px; text-align: right; }
.hud-bl { bottom: 28px; left: 32px; }
.hud-br { bottom: 28px; right: 32px; text-align: right; }

.hud-title { font-size: var(--fs-xs); font-weight: 600; color: var(--text); letter-spacing: 0.3em; }
.hud-sub { font-size: var(--fs-2xs); margin-top: 4px; color: color-mix(in srgb, var(--text) 40%, transparent); }
.hud-time { font-size: var(--fs-xs); color: var(--text); }
.hud-bpm { font-size: var(--fs-2xs); margin-top: 4px; color: color-mix(in srgb, var(--accent) 90%, transparent); }
.hud-progress {
  width: 120px; height: 2px; background: color-mix(in srgb, var(--text) 15%, transparent);
  margin-top: 8px; margin-left: auto;
}
.hud-progress-bar {
  height: 100%; background: var(--accent); transition: width var(--dur-fast) linear;
}
.hud-lr { display: flex; align-items: center; gap: 6px; font-size: var(--fs-2xs); }
.lr-bar { width: 40px; height: 2px; background: color-mix(in srgb, var(--text) 30%, transparent); }
.hud-sessions { font-size: var(--fs-2xs); margin-top: 6px; color: color-mix(in srgb, var(--text) 40%, transparent); }
.hud-dolby { font-size: var(--fs-2xs); color: color-mix(in srgb, var(--text) 40%, transparent); }
.hud-flight { font-size: var(--fs-2xs); margin-top: 4px; color: color-mix(in srgb, var(--accent) 70%, transparent); }

.splash-center {
  position: absolute;
  top: 50%; left: 50%;
  transform: translate(-50%, -50%);
  text-align: center;
  z-index: 3;
  display: flex;
  flex-direction: column;
  align-items: center;
}

.splash-mark {
  display: block;
  width: 168px;
  height: 168px;
  object-fit: contain;
  margin-bottom: calc(var(--sp-4) * -1);
}

.splash-wordmark {
  display: block;
  width: clamp(240px, 72vw, 300px);
  height: auto;
  transition: opacity var(--dur-enter) var(--ease-out);
}

.splash-tagline {
  position: relative;
  margin-top: 14px;
  font-size: var(--fs-xs);
  letter-spacing: 0.4em;
  /* 直接压在星野上，用亮度而不是浅色底保证可读性。 */
  color: color-mix(in srgb, var(--text) 90%, transparent);
  text-shadow:
    0 1px 3px color-mix(in srgb, var(--bg-surface) 90%, transparent),
    0 0 12px color-mix(in srgb, var(--bg-surface) 75%, transparent);
  transition: opacity var(--dur-enter) var(--ease-out);
  margin-left: 0.4em;
}

/* 只在文字后面铺一层羽化暗晕，不包围 logo，也不形成卡片。 */
.splash-tagline::before {
  content: '';
  position: absolute;
  inset: -10px -22px;
  z-index: -1;
  background: radial-gradient(
    ellipse at center,
    color-mix(in srgb, var(--bg-surface) 82%, transparent),
    transparent 72%
  );
  pointer-events: none;
}
.splash-input {
  margin-top: 48px;
  display: inline-block;
  padding: 14px 40px;
  border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
  border-radius: var(--radius-pill);
  font-size: var(--fs-sm);
  letter-spacing: 0.1em;
  color: color-mix(in srgb, var(--text) 80%, transparent);
  background: color-mix(in srgb, var(--bg-surface) 30%, transparent);
  backdrop-filter: blur(20px);
  transition: opacity var(--dur-enter) var(--ease-out), border-color var(--dur-fast) var(--ease-standard);
  animation: pulse-border var(--dur-pulse) var(--ease-standard) infinite;
}
@keyframes pulse-border {
  0%, 100% { border-color: color-mix(in srgb, var(--accent) 30%, transparent); }
  50% { border-color: color-mix(in srgb, var(--accent) 80%, transparent); }
}

.splash-wave {
  position: absolute;
  bottom: 80px;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  align-items: flex-end;
  gap: 2px;
  height: 48px;
  z-index: 2;
}
.wave-bar {
  width: 2px;
  background: var(--accent);
  transition: height var(--dur-fast) linear;
  border-radius: var(--radius-sm);
  opacity: 0.8;
}

/* ---- 跳过按钮（右上角，透明）------------------------------------------ */
/* 全部颜色走 token / color-mix —— 裸色值会被 check-webui-colors 判违规，
   也会在深色主题下用错明度。默认态刻意接近透明，不抢视频注意力。 */
.splash-skip {
  position: absolute;
  top: 20px;
  right: 24px;
  z-index: 4;
  padding: 7px 15px;
  background: transparent;
  border: 1px solid color-mix(in srgb, var(--text) 22%, transparent);
  border-radius: var(--radius-pill);
  color: color-mix(in srgb, var(--text) 62%, transparent);
  font-family: inherit;
  font-size: var(--fs-2xs);
  letter-spacing: 0.12em;
  cursor: pointer;
  transition:
    color var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard),
    background-color var(--dur-fast) var(--ease-standard);
}
/* hover 与 focus-visible 同等对待：键盘用户必须看到和鼠标用户一样明确的反馈。 */
.splash-skip:hover,
.splash-skip:focus-visible {
  color: var(--text);
  border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  background-color: color-mix(in srgb, var(--accent) 14%, transparent);
  outline: none;
}
/* 用 ring 而不是 outline 保证在视频上也有足够对比度。 */
.splash-skip:focus-visible {
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 70%, transparent);
}
@media (prefers-reduced-motion: reduce) {
  .splash-skip { transition: none; }
}

/* ---- 启动动画期间隐藏外壳（"覆盖整个壳"的实现）-------------------------
   为什么在 SplashView 里用 :global 而不是改 App.vue：
     · App.vue 的 sidebar/topbar 是多根模板的顶层节点，加 v-if 要改结构，且
       有其它代码依赖这些 DOM 存在（布局测量 / 快捷键作用域）——直接不渲染
       会让它们拿到 null。
     · `display:none` 保留 DOM，同时元素**不可聚焦、不进无障碍树**，
       正是"启动动画期间不应能操作外壳"要的语义。
   属性由 showSplashChrome() 在挂载时设置、卸载时清除，不污染其它路由。 */
:global(html[data-splash='1'] .sidebar),
:global(html[data-splash='1'] .topbar),
:global(html[data-splash='1'] .sidebar-resizer) {
  display: none;
}
</style>
