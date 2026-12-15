<template>
  <div
    class="doll"
    :class="dollClasses"
    :data-state="safeState"
    :data-mode="mode"
    :data-outfit="outfit ?? ''"
    :data-reduced-motion="reducedMotion ? 'true' : 'false'"
    :data-static="isSmall ? 'true' : 'false'"
    :style="cssVars"
    role="img"
    :aria-label="ariaLabel"
  >
    <svg
      class="doll-svg"
      viewBox="0 0 200 200"
      :width="size"
      :height="size"
      aria-hidden="true"
    >
      <!-- soft shadow -->
      <ellipse class="doll-shadow" cx="100" cy="176" rx="52" ry="9" />

      <!-- progress ring (working only) -->
      <circle
        v-if="safeState === 'working'"
        class="progress-ring"
        cx="100"
        cy="100"
        r="88"
        fill="none"
      />

      <!-- petal burst: one shot on done / celebrating, never ambient -->
      <g v-if="burstVisible" class="petal-burst" data-testid="petal-burst">
        <ellipse class="petal petal-1" cx="100" cy="30" rx="5" ry="8" style="--dx: -34px; --dy: -18px; --rot: -40deg" />
        <ellipse class="petal petal-2" cx="100" cy="30" rx="5" ry="8" style="--dx: 30px; --dy: -22px; --rot: 36deg" />
        <ellipse class="petal petal-3" cx="100" cy="30" rx="5" ry="8" style="--dx: -52px; --dy: 6px; --rot: -70deg" />
        <ellipse class="petal petal-4" cx="100" cy="30" rx="5" ry="8" style="--dx: 52px; --dy: 4px; --rot: 64deg" />
        <ellipse class="petal petal-5" cx="100" cy="30" rx="4" ry="7" style="--dx: -16px; --dy: -34px; --rot: -12deg" />
        <ellipse class="petal petal-6" cx="100" cy="30" rx="4" ry="7" style="--dx: 14px; --dy: -30px; --rot: 18deg" />
      </g>

      <g class="doll-body-group">
        <!-- ears / side puffs -->
        <ellipse class="ear ear-left" cx="38" cy="96" rx="17" ry="24" />
        <ellipse class="ear ear-right" cx="162" cy="96" rx="17" ry="24" />

        <!-- body / head: one round form -->
        <circle class="doll-body" cx="100" cy="102" r="66" />

        <!-- cloud cape (outfit): soft cloud behind the lower body -->
        <g v-if="outfit === 'cloud-cape'" class="outfit outfit-cloud-cape" data-testid="outfit-cloud-cape">
          <ellipse cx="100" cy="168" rx="58" ry="12" />
          <ellipse cx="66" cy="162" rx="20" ry="10" />
          <ellipse cx="134" cy="162" rx="20" ry="10" />
        </g>

        <!-- face group: tilts as one (micro-expression head tilt) -->
        <g class="doll-head-group">
          <!-- hair tuft -->
          <path class="tuft" d="M100 36 C 92 22, 98 12, 100 8 C 102 12, 108 22, 100 36 Z" />

          <!-- daisy crown (outfit): three tiny daisies across the crown -->
          <g v-if="outfit === 'daisy-crown'" class="outfit outfit-daisy-crown" data-testid="outfit-daisy-crown">
            <g class="mini-daisy" transform="translate(78 34)">
              <circle cx="0" cy="-4" r="3" /><circle cx="3.5" cy="2" r="3" /><circle cx="-3.5" cy="2" r="3" /><circle r="2.2" />
            </g>
            <g class="mini-daisy" transform="translate(100 28)">
              <circle cx="0" cy="-4" r="3" /><circle cx="3.5" cy="2" r="3" /><circle cx="-3.5" cy="2" r="3" /><circle r="2.2" />
            </g>
            <g class="mini-daisy" transform="translate(122 34)">
              <circle cx="0" cy="-4" r="3" /><circle cx="3.5" cy="2" r="3" /><circle cx="-3.5" cy="2" r="3" /><circle r="2.2" />
            </g>
          </g>

          <!-- brows: micro-expression layer, driven by --doll-brow-* vars -->
          <path class="brow brow-left" d="M67 82 Q 76 77, 85 82" />
          <path class="brow brow-right" d="M115 82 Q 124 77, 133 82" />

          <!-- blush -->
          <ellipse class="blush blush-left" cx="66" cy="118" rx="12" ry="7" />
          <ellipse class="blush blush-right" cx="134" cy="118" rx="12" ry="7" />

          <!-- open eyes (all states except closed-eye states) -->
          <g v-if="!closedEyeStates.includes(safeState)" class="eyes-open">
            <ellipse class="eye eye-left" cx="76" cy="98" rx="7" ry="9" />
            <ellipse class="eye eye-right" cx="124" cy="98" rx="7" ry="9" />
            <circle class="eye-shine eye-shine-left" cx="78.5" cy="94.5" r="2.4" />
            <circle class="eye-shine eye-shine-right" cx="126.5" cy="94.5" r="2.4" />
          </g>
          <!-- closed-eye smile (done / petted) -->
          <g v-else-if="safeState === 'done' || safeState === 'petted'" class="eyes-closed">
            <path class="eye-closed eye-closed-left" d="M68 98 Q 76 90, 84 98" />
            <path class="eye-closed eye-closed-right" d="M116 98 Q 124 90, 132 98" />
          </g>
          <!-- dozing: heavy drooping lids -->
          <g v-else class="eyes-dozing">
            <path class="eye-closed eye-dozing-left" d="M69 100 Q 76 96, 83 100" />
            <path class="eye-closed eye-dozing-right" d="M117 100 Q 124 96, 131 100" />
          </g>

          <!-- mouth: shape comes from the micro-expression table -->
          <path class="mouth" :class="mouthClasses" :d="mouthPath" />

          <!-- star pin (outfit): one small star on the cheek-side body -->
          <path
            v-if="outfit === 'star-pin'"
            class="outfit outfit-star-pin"
            data-testid="outfit-star-pin"
            d="M52 138 l 2.5 5.5 5.5 2.5 -5.5 2.5 -2.5 5.5 -2.5 -5.5 -5.5 -2.5 5.5 -2.5 Z"
          />

          <!-- golden ribbon (outfit): a small bow at the neck -->
          <g v-if="outfit === 'golden-ribbon'" class="outfit outfit-golden-ribbon" data-testid="outfit-golden-ribbon">
            <path d="M100 164 L 86 156 L 86 172 Z" />
            <path d="M100 164 L 114 156 L 114 172 Z" />
            <circle cx="100" cy="164" r="4.5" />
          </g>
        </g>

        <!-- thinking dots (thinking only) -->
        <g v-if="safeState === 'thinking'" class="thinking-dots">
          <circle class="dot dot-1" cx="158" cy="52" r="4" />
          <circle class="dot dot-2" cx="172" cy="40" r="5" />
          <circle class="dot dot-3" cx="186" cy="28" r="6" />
        </g>

        <!-- dozing Zzz (dozing only) -->
        <g v-if="safeState === 'dozing'" class="dozing-zzz">
          <text class="zzz zzz-1" x="158" y="52">z</text>
          <text class="zzz zzz-2" x="170" y="38">z</text>
          <text class="zzz zzz-3" x="184" y="24">Z</text>
        </g>

        <!-- celebrating sparkles (celebrating / proud only) -->
        <g v-if="safeState === 'celebrating' || safeState === 'proud'" class="sparkles">
          <path class="spark spark-1" d="M32 52 l 3 7 7 3 -7 3 -3 7 -3 -7 -7 -3 7 -3 Z" />
          <path class="spark spark-2" d="M168 52 l 2.5 6 6 2.5 -6 2.5 -2.5 6 -2.5 -6 -6 -2.5 6 -2.5 Z" />
        </g>

        <!-- per-mode accessories (second layer: they sway with the body) -->
        <!-- video: warm amber director's beret -->
        <g v-if="mode === 'video'" class="accessory accessory-video">
          <path d="M42 62 C 48 34, 152 34, 158 62 C 158 68, 42 68, 42 62 Z" />
          <rect x="92" y="28" width="16" height="7" rx="3.5" />
        </g>
        <!-- coding: mint headphones -->
        <g v-if="mode === 'coding'" class="accessory accessory-coding">
          <path d="M52 96 C 52 52, 148 52, 148 96" fill="none" />
          <rect x="42" y="88" width="16" height="28" rx="8" />
          <rect x="142" y="88" width="16" height="28" rx="8" />
        </g>
        <!-- office: ink-blue bow tie -->
        <g v-if="mode === 'office'" class="accessory accessory-office">
          <path d="M100 152 L 78 142 L 78 162 Z" />
          <path d="M100 152 L 122 142 L 122 162 Z" />
          <circle cx="100" cy="152" r="6" />
        </g>
        <!-- home: soft blush flower clip -->
        <g v-if="mode === 'home'" class="accessory accessory-home">
          <circle cx="146" cy="48" r="6" />
          <circle cx="156" cy="56" r="6" />
          <circle cx="146" cy="64" r="6" />
          <circle cx="136" cy="56" r="6" />
          <circle cx="146" cy="56" r="4.5" />
        </g>
      </g>
    </svg>

    <!-- v3 状态视频层：两个 video 叠放在一个与 SVG 同尺寸的盒子里，状态变化时换的是
         「不可见那一个」的 src，再用透明度交叉淡化——不直接换可见 video 的 src（会闪黑），
         也不用 display:none（会重排）。盒子留在文档流里，SVG 隐藏后布局尺寸不变。
         无 controls：娃娃是动态头像，不提供任何播放 / 暂停 / 切段控件。 -->
    <div
      v-if="activeVideoSrc"
      class="doll-video-stack"
      :style="{ width: `${size}px`, height: `${size}px` }"
    >
      <video
        ref="videoA"
        class="doll-video"
        :class="{ 'is-active': activeSlot === 'a' }"
        :src="srcA ?? undefined"
        muted
        loop
        playsinline
        preload="auto"
        :autoplay="!reducedMotion"
        aria-hidden="true"
        @error="onVideoError"
      />
      <video
        ref="videoB"
        class="doll-video"
        :class="{ 'is-active': activeSlot === 'b' }"
        :src="srcB ?? undefined"
        muted
        loop
        playsinline
        preload="auto"
        :autoplay="!reducedMotion"
        aria-hidden="true"
        @error="onVideoError"
      />
    </div>

    <!-- status dot: the doll itself is the status indicator (ref #2).
         Breathes at 2.4s while working / thinking / listening / attentive;
         steady otherwise. Small dolls (<44px) render a static dot. -->
    <span
      v-if="hasStatusDot"
      class="doll-status-dot"
      data-testid="doll-status-dot"
      aria-hidden="true"
    />

    <!-- error: a gentle offer of help — never an alarm -->
    <span v-if="safeState === 'error'" class="doll-help">Need a hand?</span>
    <span v-else-if="captionText" class="doll-caption">{{ captionText }}</span>
  </div>
</template>

<script lang="ts">
import type { ModeId } from './tokens'

/**
 * Doll state identifiers and their reachability table live in a plain <script> block:
 * <script setup> may not contain value exports, and this table is kept exported for audits.
 */
export type DollState =
  | 'idle'
  | 'listening'
  | 'thinking'
  | 'working'
  | 'done'
  | 'error'
  | 'celebrating'
  | 'looking'
  | 'puzzled'
  | 'dozing'
  | 'petted'
  | 'proud'
  | 'shy'
  | 'greeting'
  | 'attentive'

/**
 * Reachability of the 15 defined states (B-04, 2026-12-01 — honest scope).
 * Verified against the three hosts that pass `state` in (audit lane-A):
 * ModesView assigns only idle / working / thinking / done / error;
 * the pet window (MallowPetWindow) maps its events to the original 7
 * states plus petted / greeting / dozing; the chat page derives only
 * thinking / working / done / idle plus petted. Union: 10 reachable.
 * looking / puzzled / proud / shy / attentive are defined and renderable
 * but have no trigger source in any host — the design doc's trigger column
 * (mallow-upgrade-2026-11-30.md §1) states intent, not wired fact.
 * Do not present the doll as "15 states" without this qualifier, and do
 * not wire a fake trigger (e.g. a random timer) to close the gap.
 */
export const DOLL_STATE_REACHABILITY: Record<DollState, { reachable: boolean; source: string }> = {
  idle:        { reachable: true,  source: 'ModesView / 桌宠 / 聊天页：无任务时的默认态' },
  listening:   { reachable: true,  source: '桌宠事件映射（原 7 态）：用户正在说话/输入' },
  thinking:    { reachable: true,  source: 'ModesView / 聊天页：真实 Agent 计算事件' },
  working:     { reachable: true,  source: 'ModesView / 聊天页：真实 Agent 执行事件' },
  done:        { reachable: true,  source: 'ModesView / 聊天页：真实任务完成事件' },
  error:       { reachable: true,  source: 'ModesView：真实错误事件' },
  celebrating: { reachable: true,  source: '桌宠事件映射（原 7 态）：真实里程碑/完成大事' },
  looking:     { reachable: false, source: '暂无触发源：已定义渲染配方，三宿主均未接线' },
  puzzled:     { reachable: false, source: '暂无触发源：已定义渲染配方，三宿主均未接线' },
  dozing:      { reachable: true,  source: '桌宠时段纯函数与久置事件：深夜/久置无操作' },
  petted:      { reachable: true,  source: '桌宠与聊天页：真实点击娃娃（摸头）事件' },
  proud:       { reachable: false, source: '暂无触发源：已定义渲染配方，三宿主均未接线' },
  shy:         { reachable: false, source: '暂无触发源：已定义渲染配方，三宿主均未接线' },
  greeting:    { reachable: true,  source: '桌宠时段纯函数：早上打开窗口打招呼' },
  attentive:   { reachable: false, source: '暂无触发源：已定义渲染配方，三宿主均未接线' },
}

/** States reachable from a real signal (10 of the 15 defined). */
export const DOLL_REACHABLE_STATES: DollState[] = (Object.keys(DOLL_STATE_REACHABILITY) as DollState[])
  .filter(state => DOLL_STATE_REACHABILITY[state].reachable)

export type MallowOutfit = 'daisy-crown' | 'star-pin' | 'golden-ribbon' | 'cloud-cape'

/** Mouth shapes used by the micro-expression layer. */
export type DollMouth =
  | 'smile'
  | 'big-smile'
  | 'open-smile'
  | 'flat'
  | 'think'
  | 'soft-frown'
  | 'wavy'
  | 'tiny'
  | 'yawn'

/**
 * Micro-expression parameters, one set per state. Brow / eye-open /
 * mouth / blush / head-tilt / breathing amplitude combine independently:
 * the SVG renders them through CSS variables, so a state is a recipe,
 * not a hard-coded drawing.
 */
export interface DollMicroExpression {
  /** Brow lift in px (positive = raised). */
  browLift: number
  /** Brow tilt in degrees (positive = inner ends down, worried/puzzled). */
  browTilt: number
  /** Eye openness, 0 (shut) .. 1.15 (wide). */
  eyeOpen: number
  mouth: DollMouth
  /** Blush opacity, 0 .. 1. */
  blush: number
  /** Head tilt in degrees (negative = tilt left). */
  headTilt: number
  /** Breathing amplitude, 0 (still) .. 1 (full). */
  breatheAmp: number
}

export interface DollCompanionProps {
  /** What the app is doing — drives the doll's expression and motion.
   *  Must come from real agent / app events; the doll never invents a state.
   *  Reachability: see DOLL_STATE_REACHABILITY — 15 states defined,
   *  10 reachable from real signals, 5 defined but untriggered. */
  state?: DollState
  /** Which mode the doll is dressed for. */
  mode?: ModeId
  /** Rendered size in px (width = height). */
  size?: number
  /** Optional extra dressing. Undefined = the mode's default dressing only. */
  outfit?: MallowOutfit
  /** 由调用方声明的主形象：传 true 时以 v3 状态视频渲染（按状态循环播放、自动交叉淡化、
   *  零播放控件、放不出来时如实回落 SVG）；不传时仍是纯 SVG，无任何资源请求。 */
  video?: boolean
  /** 性别版本；不传则读本地设置 marguerite.mallow.gender（默认 w）。 */
  gender?: 'w' | 'm'
}
</script>

<script setup lang="ts">
/**
 * Marguerite — the doll companion.
 * Original character: a soft, round, cream-coloured doll ("Mallow").
 * Pure inline SVG + CSS. No image elements, no image assets, no external fetch.
 * The doll is an emotional anchor in the top-left companion rail:
 * it never blocks work and never speaks for the user.
 *
 * NOTE: the template must start with the .doll element (no leading HTML
 * comment) — @vue/test-utils reads root attributes/classes off the first
 * element, and a leading comment makes the mount root a comment node
 * (the pre-upgrade tests read data-state / data-mode / aria-label off it).
 *
 * 15 states defined (2026-11-30 Mallow upgrade, route 1):
 * idle | listening | thinking | working | done | error | celebrating
 * + looking | puzzled | dozing | petted | proud | shy | greeting | attentive.
 * Honest scope (B-04, 2026-12-01): all 15 states are defined and
 * renderable, but only 10 are reachable from real signals — see
 * DOLL_STATE_REACHABILITY below. looking / puzzled / proud / shy /
 * attentive have rendering recipes only; no host wires a trigger for
 * them yet, and this component must not invent one. Do not call the
 * doll "15 states" without that qualifier.
 * The doll only renders the state its parent passes in — thinking /
 * working / done / error must come from real agent events; this component
 * never invents a state on its own. Blink is a micro-expression, not a state.
 */
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import type { CSSProperties } from 'vue'
import { getModeTokens, sharedMotion } from './tokens'
import { MALLOW_VIDEO_CROSSFADE_MS, mallowVideoUrl, readMallowGender } from './mallowVideo'
import type { MallowGender } from './mallowVideo'
import { useMotionPreference } from '@/composables/useMotionPreference'

const DOLL_STATE_LIST: DollState[] = [
  'idle', 'listening', 'thinking', 'working', 'done', 'error', 'celebrating',
  'looking', 'puzzled', 'dozing', 'petted', 'proud', 'shy', 'greeting', 'attentive',
]

function isDollState(value: unknown): value is DollState {
  return typeof value === 'string' && (DOLL_STATE_LIST as string[]).includes(value)
}

const DOLL_MOUTH_PATHS: Record<DollMouth, string> = {
  smile: 'M90 118 Q 100 126, 110 118',
  'big-smile': 'M88 118 Q 100 132, 112 118',
  'open-smile': 'M89 118 Q 100 131, 111 118',
  flat: 'M92 120 Q 100 122, 108 120',
  think: 'M96 120 Q 100 124, 104 120',
  'soft-frown': 'M92 122 Q 100 118, 108 122',
  wavy: 'M90 121 Q 96 117, 100 121 Q 104 125, 110 121',
  tiny: 'M94 121 Q 100 125, 106 121',
  yawn: 'M96 122 Q 100 126, 104 122',
}

const DOLL_MICRO_EXPRESSIONS: Record<DollState, DollMicroExpression> = {
  idle:        { browLift: 0, browTilt: 0,  eyeOpen: 1,    mouth: 'smile',      blush: 0.65, headTilt: 0,  breatheAmp: 0.5 },
  listening:   { browLift: 2, browTilt: 0,  eyeOpen: 1.05, mouth: 'smile',      blush: 0.65, headTilt: 2,  breatheAmp: 0.6 },
  thinking:    { browLift: 3, browTilt: 4,  eyeOpen: 0.9,  mouth: 'think',      blush: 0.5,  headTilt: -7, breatheAmp: 0.4 },
  working:     { browLift: 1, browTilt: 0,  eyeOpen: 0.75, mouth: 'flat',       blush: 0.45, headTilt: 0,  breatheAmp: 0.7 },
  done:        { browLift: 2, browTilt: 0,  eyeOpen: 0,    mouth: 'big-smile',  blush: 0.85, headTilt: 0,  breatheAmp: 0.8 },
  error:       { browLift: 3, browTilt: 8,  eyeOpen: 0.7,  mouth: 'soft-frown', blush: 0.4,  headTilt: 2,  breatheAmp: 0.25 },
  celebrating: { browLift: 4, browTilt: 0,  eyeOpen: 1.1,  mouth: 'open-smile', blush: 0.9,  headTilt: 0,  breatheAmp: 1 },
  looking:     { browLift: 2, browTilt: 0,  eyeOpen: 1.05, mouth: 'tiny',       blush: 0.55, headTilt: 3,  breatheAmp: 0.5 },
  puzzled:     { browLift: 4, browTilt: 10, eyeOpen: 0.95, mouth: 'wavy',       blush: 0.5,  headTilt: -9, breatheAmp: 0.35 },
  dozing:      { browLift: -2, browTilt: 0, eyeOpen: 0,    mouth: 'yawn',       blush: 0.4,  headTilt: 5,  breatheAmp: 0.3 },
  petted:      { browLift: 1, browTilt: 0,  eyeOpen: 0,    mouth: 'big-smile',  blush: 1,    headTilt: 4,  breatheAmp: 0.6 },
  proud:       { browLift: 3, browTilt: 0,  eyeOpen: 1.1,  mouth: 'open-smile', blush: 0.8,  headTilt: -3, breatheAmp: 0.9 },
  shy:         { browLift: 2, browTilt: 6,  eyeOpen: 0.8,  mouth: 'tiny',       blush: 1,    headTilt: 6,  breatheAmp: 0.35 },
  greeting:    { browLift: 4, browTilt: 0,  eyeOpen: 1.1,  mouth: 'open-smile', blush: 0.85, headTilt: -2, breatheAmp: 0.8 },
  attentive:   { browLift: 3, browTilt: 0,  eyeOpen: 1.15, mouth: 'smile',      blush: 0.6,  headTilt: 0,  breatheAmp: 0.55 },
}

const props = withDefaults(defineProps<DollCompanionProps>(), {
  state: 'idle',
  mode: 'home',
  size: 120,
  outfit: undefined,
  video: false,
  gender: undefined,
})

/** Unknown runtime values fall back to idle — never render a broken face. */
const safeState = computed<DollState>(() =>
  isDollState(props.state) ? props.state : 'idle',
)

/* ── prefers-reduced-motion（声明在视频层之前）───────────────────────
   视频层的 autoplay 与 play() 都要先读它，所以这段必须排在视频层前面；
   初值在 setup 阶段同步读一次，避免首帧就带着 autoplay 播放起来。 */
const osReducedMotion = ref(
  typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia('(prefers-reduced-motion: reduce)').matches
    : false,
)
// 两条触发源效果同一套：OS 的 prefers-reduced-motion，或应用内「设置 → 外观 → 减少动效」
// （useMotionPreference 写 html[data-motion='reduced']；JS 驱动的视频/眨眼/花瓣不能只靠 CSS kill-switch）。
const appMotion = useMotionPreference()
const reducedMotion = computed(() => osReducedMotion.value || appMotion.reduced.value)
let mediaQuery: MediaQueryList | null = null
let onChange: ((e: MediaQueryListEvent) => void) | null = null

onMounted(() => {
  if (typeof window === 'undefined' || !window.matchMedia) return
  mediaQuery = window.matchMedia('(prefers-reduced-motion: reduce)')
  osReducedMotion.value = mediaQuery.matches
  onChange = (e: MediaQueryListEvent) => {
    osReducedMotion.value = e.matches
    scheduleBlink()
  }
  mediaQuery.addEventListener('change', onChange)
})

/* ── v3 状态视频层 ───────────────────────────────────────────────────
   状态仍然只来自父组件传入的真实事件；这里只把状态映射成片名。
   映射不到、未开 video、或片子真的放不出来（加载失败 / 自动播放被拒）时
   activeVideoSrc 为 null，模板不渲染 video，SVG 兜底原样保留。 */
const genderRef = ref<MallowGender>(props.gender ?? readMallowGender())
const mappedSrc = computed<string | null>(() =>
  props.video ? mallowVideoUrl(safeState.value, genderRef.value) : null,
)
/** 片子放不出来：本次挂载内粘住，回落 SVG（素材是随包发布的本地文件，重试没有意义）。 */
const videoFailed = ref(false)
const activeVideoSrc = computed<string | null>(() =>
  videoFailed.value ? null : mappedSrc.value,
)
const srcA = ref<string | null>(null)
const srcB = ref<string | null>(null)
const activeSlot = ref<'a' | 'b'>('a')
const videoA = ref<HTMLVideoElement | null>(null)
const videoB = ref<HTMLVideoElement | null>(null)

/** 让当前槽位按「减少动效」偏好播放；被拒绝就如实回落 SVG，绝不谎称视频在播。 */
function syncVideoPlayback(): void {
  if (!activeVideoSrc.value) return
  const el = activeSlot.value === 'a' ? videoA.value : videoB.value
  if (!el) return
  if (reducedMotion.value) {
    // 减少动效：只留首帧，不自动循环播放。
    el.pause()
    return
  }
  const played = el.play()
  if (played && typeof played.catch === 'function') {
    played.catch((error: unknown) => {
      console.warn('[mallow] 状态视频无法自动播放，回落到 SVG 兜底：', error)
      videoFailed.value = true
    })
  }
}

function onVideoError(event: Event): void {
  const el = event.target as HTMLVideoElement | null
  console.warn('[mallow] 状态视频加载失败，回落到 SVG 兜底：', el?.currentSrc || el?.src || '(未知片源)')
  videoFailed.value = true
}

async function applyVideoSrc(next: string | null): Promise<void> {
  if (!next) {
    srcA.value = null
    srcB.value = null
    return
  }
  if (!srcA.value && !srcB.value) {
    srcA.value = next
    activeSlot.value = 'a'
    return
  }
  const nextSlot: 'a' | 'b' = activeSlot.value === 'a' ? 'b' : 'a'
  if (nextSlot === 'a') srcA.value = next
  else srcB.value = next
  activeSlot.value = nextSlot
  // 等 Vue 把新 src 落到 DOM 上再 load()：此刻读到的是旧 src，直接 load 会放错片。
  await nextTick()
  if (activeSlot.value !== nextSlot) return
  const el = nextSlot === 'a' ? videoA.value : videoB.value
  if (el) el.load()
  syncVideoPlayback()
}

watch(activeVideoSrc, (next) => {
  void applyVideoSrc(next)
}, { immediate: true })
watch(reducedMotion, () => {
  syncVideoPlayback()
  scheduleBlink()
})

function onGenderEvent(event: Event): void {
  const detail = (event as CustomEvent).detail
  if (detail === 'w' || detail === 'm') genderRef.value = detail
}
onMounted(() => {
  window.addEventListener('marguerite:mallow-gender', onGenderEvent)
  // 首帧由 autoplay 属性接管；这里再显式 play 一次，才拿得到「被拒绝」这个信号。
  syncVideoPlayback()
})
onUnmounted(() => window.removeEventListener('marguerite:mallow-gender', onGenderEvent))

const micro = computed<DollMicroExpression>(() => DOLL_MICRO_EXPRESSIONS[safeState.value])
const mouthPath = computed(() => DOLL_MOUTH_PATHS[micro.value.mouth])

/** Smile hook kept for the pre-upgrade contract: `mouth-smile` is present
 *  whenever the mouth is any smile variant (smile / big-smile / open-smile). */
const mouthClasses = computed(() => [
  `mouth-${micro.value.mouth}`,
  { 'mouth-smile': ['smile', 'big-smile', 'open-smile'].includes(micro.value.mouth) },
])

/** States whose eyes are drawn closed. */
const closedEyeStates: DollState[] = ['done', 'petted', 'dozing']

const tokens = computed(() => getModeTokens(props.mode))

/** CSS variables: palette follows the mode, never a hard-coded colour;
 *  micro-expression values follow the state. */
const cssVars = computed<CSSProperties>(() => ({
  '--doll-body': tokens.value.doll.body,
  '--doll-blush': tokens.value.doll.blush,
  '--doll-accent': tokens.value.doll.accent,
  '--doll-accent-soft': tokens.value.doll.accentSoft,
  '--doll-bob': tokens.value.motion.dollBob,
  '--doll-breathe': tokens.value.motion.breathe,
  '--doll-easing': tokens.value.motion.easing,
  '--doll-mark-lock': sharedMotion.markLock,
  '--doll-brow-lift': `${micro.value.browLift}px`,
  '--doll-brow-tilt': `${micro.value.browTilt}deg`,
  '--doll-eye-open': String(micro.value.eyeOpen),
  '--doll-blush-opacity': String(micro.value.blush),
  '--doll-head-tilt': `${micro.value.headTilt}deg`,
  '--doll-breathe-amp': String(micro.value.breatheAmp),
  // 交叉淡化时长的唯一真源：mallowVideo.ts 的 MALLOW_VIDEO_CROSSFADE_MS。
  '--doll-video-crossfade': `${MALLOW_VIDEO_CROSSFADE_MS}ms`,
} as CSSProperties))

const dollClasses = computed(() => [
  `doll--${safeState.value}`,
  `doll--${props.mode}`,
  { 'doll--reduced-motion': reducedMotion.value },
  { 'doll--static': isSmall.value },
  { 'doll--blinking': blinking.value },
  { 'doll--video': !!activeVideoSrc.value },
])

/** Small dolls (<44px) render a still frame only — no motion, no
 *  breathing dot animation (ref #10 / §6.3). */
const isSmall = computed(() => props.size < 44)

const hasStatusDot = computed(() =>
  ['working', 'thinking', 'listening', 'attentive'].includes(safeState.value),
)

const captionText = computed(() => {
  const captions: Partial<Record<DollState, string>> = {
    listening: 'Listening…',
    thinking: 'Thinking…',
    looking: 'Looking around…',
    puzzled: 'Hmm…',
    dozing: 'Sleepy…',
    petted: 'Hee~',
    proud: 'I did it!',
    shy: '…',
    greeting: 'Hello!',
    attentive: "I'm all ears",
  }
  return captions[safeState.value] ?? ''
})

const ariaLabel = computed(() => {
  const stateText: Record<DollState, string> = {
    idle: 'Mallow is resting, soft and still',
    listening: 'Mallow is listening, ears up',
    thinking: 'Mallow is thinking, head tilted',
    working: 'Mallow is working on it',
    done: 'Mallow finished — all done, smiling',
    error: 'Mallow is stuck, but ready to help',
    celebrating: 'Mallow is celebrating, hopping with joy',
    looking: 'Mallow is looking around, curious',
    puzzled: 'Mallow is puzzled, head tilted the other way',
    dozing: 'Mallow is dozing off, sleepy',
    petted: 'Mallow is being petted, eyes closed in a happy squint',
    proud: 'Mallow is proud, bouncing with pride',
    shy: 'Mallow is shy, blushing',
    greeting: 'Mallow is waving hello',
    attentive: 'Mallow is listening closely, fully focused',
  }
  return `Marguerite companion, ${tokens.value.label} mode. ${stateText[safeState.value]}.`
})

/* Randomised blink (micro-expression, not a state): every 2.5–6s, lasting
   120–180ms. Never a mechanical loop; skipped when small, reduced-motion,
   or the eyes are already drawn closed. */
const blinking = ref(false)
let blinkTimer: ReturnType<typeof setTimeout> | null = null
let blinkEndTimer: ReturnType<typeof setTimeout> | null = null

function clearBlinkTimers() {
  if (blinkTimer) { clearTimeout(blinkTimer); blinkTimer = null }
  if (blinkEndTimer) { clearTimeout(blinkEndTimer); blinkEndTimer = null }
}

function scheduleBlink() {
  clearBlinkTimers()
  if (isSmall.value || reducedMotion.value) return
  if (closedEyeStates.includes(safeState.value)) return
  const delay = 2500 + Math.random() * 3500
  blinkTimer = setTimeout(() => {
    blinking.value = true
    const duration = 120 + Math.random() * 60
    blinkEndTimer = setTimeout(() => {
      blinking.value = false
      scheduleBlink()
    }, duration)
  }, delay)
}

/* Petal burst: fires once when entering done / celebrating, then clears.
   Never ambient, never looping. */
const burstVisible = ref(false)
let burstTimer: ReturnType<typeof setTimeout> | null = null

function maybeBurst(next: DollState) {
  if (burstTimer) { clearTimeout(burstTimer); burstTimer = null }
  burstVisible.value = false
  if ((next === 'done' || next === 'celebrating') && !isSmall.value && !reducedMotion.value) {
    burstVisible.value = true
    burstTimer = setTimeout(() => { burstVisible.value = false }, 900)
  }
}

watch(safeState, (next, prev) => {
  if (next !== prev) {
    maybeBurst(next)
    scheduleBlink()
  }
})

onMounted(() => {
  maybeBurst(safeState.value)
  scheduleBlink()
})

onUnmounted(() => {
  if (mediaQuery && onChange) mediaQuery.removeEventListener('change', onChange)
  clearBlinkTimers()
  if (burstTimer) clearTimeout(burstTimer)
})
</script>

<style scoped>
.doll {
  display: inline-flex;
  flex-direction: column;
  align-items: center;
  gap: var(--sp-1);
  --doll-bob: 2.4s;
  --doll-breathe: 2.4s;
  --doll-easing: cubic-bezier(0.34, 1.56, 0.64, 1);
  --doll-brow-lift: 0px;
  --doll-brow-tilt: 0deg;
  --doll-eye-open: 1;
  --doll-blush-opacity: 0.65;
  --doll-head-tilt: 0deg;
  --doll-breathe-amp: 0.5;
  user-select: none;
}

.doll-svg {
  display: block;
  overflow: visible;
  /* Entrance: fade in + gentle rise, once on mount. */
  animation: doll-enter var(--dur-enter) var(--doll-easing) both;
}

/* ── v3 状态视频层 ────────────────────────────────────────────────
   两个 video 叠放在 .doll-video-stack 同一格；只有 is-active 那个不透明，
   换状态时靠透明度交叉淡化（时长来自 --doll-video-crossfade，唯一真源在
   mallowVideo.ts 的 MALLOW_VIDEO_CROSSFADE_MS），不换可见 video 的 src（会闪黑），
   也不用 display:none（会重排）。视频接管后 SVG 隐藏（同一位置只留一个形象）。 */
.doll--video .doll-svg {
  display: none;
}

.doll-video-stack {
  position: relative;
  display: block;
  flex: none;
  /* v3 状态片是纯黑底方形：切圆角让它读作头像，而不是一段裸视频帧。 */
  border-radius: var(--radius-md);
  overflow: hidden;
}

.doll-video {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
  opacity: 0;
  transition: opacity var(--doll-video-crossfade) var(--ease-out);
  pointer-events: none;
}

.doll-video.is-active {
  opacity: 1;
}

.doll--reduced-motion .doll-video {
  transition: none;
}

.doll-shadow {
  fill: var(--pet-hairline-10);
}

.doll-body {
  fill: var(--doll-body);
  stroke: var(--pet-hairline-6);
  stroke-width: 1;
}

.ear {
  fill: var(--doll-body);
  stroke: var(--pet-hairline-5);
  stroke-width: 1;
  transform-origin: center;
  transform-box: fill-box;
  transition: transform var(--dur-enter) var(--doll-easing);
}

/* State changes interpolate (200–350ms) instead of snapping, so
   done → idle and petted → previous state settle gently. */
.doll-body-group {
  transition: transform var(--dur-enter) var(--doll-easing);
}

.doll-head-group {
  transform: rotate(var(--doll-head-tilt));
  transform-origin: 100px 110px;
  transition: transform var(--dur-enter) var(--doll-easing);
}

.tuft {
  fill: var(--doll-accent-soft);
}

.blush {
  fill: var(--doll-blush);
  opacity: var(--doll-blush-opacity);
  transition: opacity var(--dur-enter) var(--ease-out);
}

.brow {
  fill: none;
  stroke: var(--pet-ink);
  stroke-width: 2.5;
  stroke-linecap: round;
  transform-origin: center;
  transform-box: fill-box;
  transition: transform var(--dur-enter) var(--doll-easing);
  opacity: 0.75;
}

.brow-left {
  transform: translateY(calc(var(--doll-brow-lift) * -1)) rotate(calc(var(--doll-brow-tilt) * -1));
}

.brow-right {
  transform: translateY(calc(var(--doll-brow-lift) * -1)) rotate(var(--doll-brow-tilt));
}

.eye {
  fill: var(--pet-ink);
  transform-origin: center;
  transform-box: fill-box;
  transform: scaleY(var(--doll-eye-open));
  transition: transform var(--dur-fast) var(--ease-out);
}

.eye-shine {
  fill: var(--pet-white);
}

.eye-closed {
  fill: none;
  stroke: var(--pet-ink);
  stroke-width: 3;
  stroke-linecap: round;
}

.mouth {
  fill: none;
  stroke: var(--pet-ink);
  stroke-width: 3;
  stroke-linecap: round;
  transition: d var(--dur-enter) var(--ease-out);
}

.mouth-think {
  stroke-width: 2.5;
}

.mouth-tiny,
.mouth-yawn {
  stroke-width: 2.5;
}

.dot {
  fill: var(--doll-accent);
}

.spark {
  fill: var(--doll-accent);
}

.petal {
  fill: var(--doll-accent);
  opacity: 0;
  transform-origin: center;
  transform-box: fill-box;
  animation: doll-petal-fly var(--dur-ambient-900) var(--ease-out) forwards;
}

.zzz {
  fill: var(--doll-accent);
  font-size: 14px;
  font-weight: 700;
  font-family: inherit;
}

.progress-ring {
  stroke: var(--doll-accent);
  stroke-width: 4;
  stroke-linecap: round;
  stroke-dasharray: 120 433;
  transform-origin: 100px 100px;
}

.doll-status-dot {
  width: 10px;
  height: 10px;
  border-radius: 999px;
  background: var(--doll-accent);
  /* Working language: one breath, 2.4s in + 2.4s out, ease-in-out (ref #4). */
  animation: doll-breathe var(--doll-breathe) ease-in-out infinite;
}

/* Mode change: accessory colour cross-fades instead of snapping
   (ref §5.2 — 220–300ms ease-out on mode switch). */
.doll-body-group .accessory path,
.doll-body-group .accessory rect,
.doll-body-group .accessory circle {
  transition: fill var(--dur-base) var(--ease-out), stroke var(--dur-base) var(--ease-out);
}

/* Second layer: accessories sway a beat behind the body. */
.doll-body-group .accessory {
  transform-origin: 100px 60px;
  transform-box: view-box;
  animation: doll-accessory-sway var(--doll-breathe) ease-in-out infinite;
}

.accessory-video path,
.accessory-video rect {
  fill: var(--doll-accent);
}

.accessory-coding path {
  stroke: var(--doll-accent);
  stroke-width: 6;
  stroke-linecap: round;
}

.accessory-coding rect {
  fill: var(--doll-accent);
}

.accessory-office path {
  fill: var(--doll-accent);
}

.accessory-office circle {
  fill: var(--doll-accent);
}

.accessory-home circle {
  fill: var(--doll-accent);
}

.accessory-home circle:last-child {
  fill: var(--pet-white);
}

/* Outfits: small, restrained, accent-coloured. */
.outfit-daisy-crown circle {
  fill: var(--pet-white);
}

.outfit-daisy-crown circle:last-child {
  fill: var(--doll-accent);
}

.outfit-star-pin {
  fill: var(--doll-accent);
}

.outfit-golden-ribbon path {
  fill: var(--pet-gold);
}

.outfit-golden-ribbon circle {
  fill: var(--pet-gold-deep);
}

.outfit-cloud-cape ellipse {
  fill: var(--doll-accent-soft);
  opacity: 0.9;
}

.doll-help,
.doll-caption {
  font-size: 12px;
  line-height: 1.4;
  color: var(--pet-ink);
  background: var(--doll-accent-soft);
  border: 1px solid var(--pet-hairline-6);
  border-radius: 999px;
  padding: 2px 10px;
  white-space: nowrap;
}

/* ---------- states: each one visibly distinct ---------- */

/* idle — slow blink + gentle bob; breathing amplitude follows the state */
.doll--idle .doll-body-group {
  animation: doll-bob var(--doll-breathe) ease-in-out infinite;
}

/* listening — ears up + soft pulse */
.doll--listening .doll-body-group {
  animation: doll-pulse var(--dur-pulse) ease-in-out infinite;
}

.doll--listening .ear-left {
  transform: translateY(-5px) rotate(-8deg);
}

.doll--listening .ear-right {
  transform: translateY(-5px) rotate(8deg);
}

/* thinking — tilted head (via --doll-head-tilt) + drifting dots */
.doll--thinking .dot {
  animation: doll-drift var(--dur-ambient-1600) ease-in-out infinite;
}

.doll--thinking .dot-2 {
  animation-delay: 0.2s;
}

.doll--thinking .dot-3 {
  animation-delay: 0.4s;
}

/* working — focused + small progress ring */
.doll--working .progress-ring {
  animation: doll-spin var(--dur-ambient-1600) linear infinite;
}

.doll--working .doll-body-group {
  animation: doll-bob var(--doll-breathe) ease-in-out infinite;
}

/* done — happy bounce + closed-eye smile + one petal burst */
.doll--done .doll-body-group {
  animation: doll-bounce var(--dur-ambient-900) var(--doll-easing) infinite;
}

/* error — soft droop, gentle colours, offers help. No alarming colours. */
.doll--error .doll-body-group {
  transform: translateY(4px) rotate(2deg);
  transform-origin: 100px 110px;
}

.doll--error .ear-left,
.doll--error .ear-right {
  transform: translateY(3px);
}

/* celebrating — tiny hop + twinkling sparkles + one petal burst */
.doll--celebrating .doll-body-group {
  animation: doll-hop var(--dur-ambient-700) var(--doll-easing) infinite;
}

.doll--celebrating .spark {
  animation: doll-twinkle var(--dur-ambient-900) ease-in-out infinite;
}

.doll--celebrating .spark-2 {
  animation-delay: 0.3s;
}

/* looking — eyes glance side to side, slow curious bob */
.doll--looking .doll-body-group {
  animation: doll-bob var(--dur-ambient-3200) ease-in-out infinite;
}

.doll--looking .eyes-open {
  animation: doll-glance var(--dur-ambient-3200) ease-in-out infinite;
}

/* puzzled — tilted head (via --doll-head-tilt) + one ear cocked */
.doll--puzzled .ear-right {
  transform: translateY(-4px) rotate(6deg);
}

.doll--puzzled .doll-body-group {
  animation: doll-bob var(--dur-ambient-2800) ease-in-out infinite;
}

/* dozing — slow sink, heavy lids, drifting Zzz */
.doll--dozing .doll-body-group {
  animation: doll-dozing var(--dur-ambient-4800) ease-in-out infinite;
}

.doll--dozing .zzz {
  animation: doll-zzz var(--dur-ambient-2400) ease-out infinite;
}

.doll--dozing .zzz-2 {
  animation-delay: 0.8s;
}

.doll--dozing .zzz-3 {
  animation-delay: 1.6s;
}

/* petted — squash & stretch happy squint, blush at full */
.doll--petted .doll-body-group {
  animation: doll-petted var(--dur-slow) ease-in-out infinite;
}

/* proud — squash & stretch bounce, sparkles */
.doll--proud .doll-body-group {
  animation: doll-proud var(--dur-ambient-800) var(--doll-easing) infinite;
}

.doll--proud .spark {
  animation: doll-twinkle var(--dur-ambient-900) ease-in-out infinite;
}

.doll--proud .spark-2 {
  animation-delay: 0.3s;
}

/* shy — small, tilted away, blush at full, eyes lowered */
.doll--shy .doll-body-group {
  transform: scale(0.98);
  transform-origin: 100px 110px;
}

.doll--shy .eye {
  transform: translateY(2px) scaleY(0.8);
}

/* greeting — wave sway (rotate ±4deg) + open smile */
.doll--greeting .doll-body-group {
  animation: doll-wave var(--dur-ambient-900) ease-in-out infinite;
}

/* attentive — ears up, eyes wide, leaning in, slow pulse */
.doll--attentive .doll-body-group {
  animation: doll-pulse var(--dur-ambient-2200) ease-in-out infinite;
}

.doll--attentive .ear-left {
  transform: translateY(-6px) rotate(-10deg);
}

.doll--attentive .ear-right {
  transform: translateY(-6px) rotate(10deg);
}

/* Randomised blink（JS 打类）：闭眼走最短档 --dur-fast。 */
.doll--blinking .eye {
  transform: scaleY(0.08);
  transition-duration: var(--dur-fast);
}

@keyframes doll-enter {
  from { opacity: 0; transform: translateY(6px); }
  to { opacity: 1; transform: translateY(0); }
}

@keyframes doll-breathe {
  0%, 100% { opacity: 0.45; transform: scale(0.86); }
  50% { opacity: 1; transform: scale(1.12); }
}

@keyframes doll-bob {
  0%, 100% { transform: translateY(0) scale(1, 1); }
  50% { transform: translateY(calc(-4px * var(--doll-breathe-amp, 0.5))) scale(1.005, 0.995); }
}

@keyframes doll-pulse {
  0%, 100% { transform: scale(1); }
  50% { transform: scale(1.03); }
}

@keyframes doll-drift {
  0%, 100% { transform: translateY(0); opacity: 0.55; }
  50% { transform: translateY(-5px); opacity: 1; }
}

@keyframes doll-spin {
  to { transform: rotate(360deg); }
}

@keyframes doll-bounce {
  0%, 100% { transform: translateY(0) scale(1, 1); }
  40% { transform: translateY(-8px) scale(0.98, 1.03); }
  70% { transform: translateY(0) scale(1.04, 0.96); }
}

@keyframes doll-hop {
  0%, 100% { transform: translateY(0) scale(1, 1); }
  50% { transform: translateY(-10px) scale(0.97, 1.04); }
}

@keyframes doll-twinkle {
  0%, 100% { opacity: 0.4; transform: scale(0.85); }
  50% { opacity: 1; transform: scale(1.1); }
}

@keyframes doll-glance {
  0%, 100% { transform: translateX(0); }
  25% { transform: translateX(3px); }
  75% { transform: translateX(-3px); }
}

@keyframes doll-dozing {
  0%, 100% { transform: translateY(0) scale(1, 1); }
  50% { transform: translateY(3px) scale(1.01, 0.99); }
}

@keyframes doll-zzz {
  0% { opacity: 0; transform: translateY(4px); }
  30% { opacity: 1; }
  100% { opacity: 0; transform: translateY(-6px); }
}

@keyframes doll-petted {
  0%, 100% { transform: scale(1, 1); }
  50% { transform: scale(1.03, 0.97); }
}

@keyframes doll-proud {
  0%, 100% { transform: translateY(0) scale(1, 1); }
  40% { transform: translateY(-9px) scale(0.97, 1.04); }
  70% { transform: translateY(0) scale(1.05, 0.95); }
}

@keyframes doll-wave {
  0%, 100% { transform: rotate(0deg) translateY(0); }
  25% { transform: rotate(-4deg) translateY(-2px); }
  75% { transform: rotate(4deg) translateY(-2px); }
}

@keyframes doll-accessory-sway {
  0%, 100% { transform: rotate(0deg); }
  50% { transform: rotate(2deg); }
}

@keyframes doll-petal-fly {
  0% { opacity: 0; transform: translate(0, 0) rotate(0deg) scale(0.6); }
  20% { opacity: 1; }
  100% { opacity: 0; transform: translate(var(--dx, 0), var(--dy, 0)) rotate(var(--rot, 0deg)) scale(1); }
}

/* Small dolls (<44px): still frame only (ref #10 / §6.3). */
.doll--static.doll--static *,
.doll--static.doll--static *::before,
.doll--static.doll--static *::after {
  animation: none;
  transition: none;
}

.doll--static .doll-status-dot {
  opacity: 0.8;
}

/* prefers-reduced-motion: no bobbing, blinking, hopping or spinning. */
@media (prefers-reduced-motion: reduce) {
  .doll.doll *,
  .doll.doll *::before,
  .doll.doll *::after {
    animation: none;
    transition: none;
  }
  .doll--error .doll-body-group,
  .doll--shy .doll-body-group {
    transform: none;
  }
  .doll-head-group {
    transform: none;
  }
}

.doll--reduced-motion.doll--reduced-motion *,
.doll--reduced-motion.doll--reduced-motion *::before,
.doll--reduced-motion.doll--reduced-motion *::after {
  animation: none;
  transition: none;
}

.doll--reduced-motion .doll-head-group {
  transform: none;
}
</style>
