<template>
  <!--
    Marguerite — the doll companion.
    Original character: a soft, round, cream-coloured doll ("Mallow").
    Pure inline SVG + CSS. No image elements, no image assets, no external fetch.
    The doll is an emotional anchor in the top-left companion rail:
    it never blocks work and never speaks for the user.
  -->
  <div
    class="doll"
    :class="dollClasses"
    :data-state="state"
    :data-mode="mode"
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
        v-if="state === 'working'"
        class="progress-ring"
        cx="100"
        cy="100"
        r="88"
        fill="none"
      />

      <g class="doll-body-group">
        <!-- ears / side puffs -->
        <ellipse class="ear ear-left" cx="38" cy="96" rx="17" ry="24" />
        <ellipse class="ear ear-right" cx="162" cy="96" rx="17" ry="24" />

        <!-- body / head: one round form -->
        <circle class="doll-body" cx="100" cy="102" r="66" />

        <!-- hair tuft -->
        <path class="tuft" d="M100 36 C 92 22, 98 12, 100 8 C 102 12, 108 22, 100 36 Z" />

        <!-- blush -->
        <ellipse class="blush blush-left" cx="66" cy="118" rx="12" ry="7" />
        <ellipse class="blush blush-right" cx="134" cy="118" rx="12" ry="7" />

        <!-- open eyes (all states except done) -->
        <g v-if="state !== 'done'" class="eyes-open">
          <ellipse class="eye eye-left" cx="76" cy="98" rx="7" ry="9" />
          <ellipse class="eye eye-right" cx="124" cy="98" rx="7" ry="9" />
          <circle class="eye-shine eye-shine-left" cx="78.5" cy="94.5" r="2.4" />
          <circle class="eye-shine eye-shine-right" cx="126.5" cy="94.5" r="2.4" />
        </g>
        <!-- closed-eye smile (done only) -->
        <g v-else class="eyes-closed">
          <path class="eye-closed eye-closed-left" d="M68 98 Q 76 90, 84 98" />
          <path class="eye-closed eye-closed-right" d="M116 98 Q 124 90, 132 98" />
        </g>

        <!-- mouth: shape changes with state -->
        <path v-if="state === 'done'" class="mouth mouth-smile" d="M88 118 Q 100 130, 112 118" />
        <path v-else-if="state === 'thinking'" class="mouth mouth-think" d="M96 120 Q 100 124, 104 120" />
        <path v-else-if="state === 'error'" class="mouth mouth-soft" d="M92 122 Q 100 118, 108 122" />
        <path v-else class="mouth mouth-smile" d="M90 118 Q 100 126, 110 118" />

        <!-- thinking dots (thinking only) -->
        <g v-if="state === 'thinking'" class="thinking-dots">
          <circle class="dot dot-1" cx="158" cy="52" r="4" />
          <circle class="dot dot-2" cx="172" cy="40" r="5" />
          <circle class="dot dot-3" cx="186" cy="28" r="6" />
        </g>

        <!-- celebrating sparkles (celebrating only) -->
        <g v-if="state === 'celebrating'" class="sparkles">
          <path class="spark spark-1" d="M32 52 l 3 7 7 3 -7 3 -3 7 -3 -7 -7 -3 7 -3 Z" />
          <path class="spark spark-2" d="M168 52 l 2.5 6 6 2.5 -6 2.5 -2.5 6 -2.5 -6 -6 -2.5 6 -2.5 Z" />
        </g>

        <!-- per-mode accessories -->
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

    <!-- status dot: the doll itself is the status indicator (ref #2).
         Breathes at 2.4s while working / thinking / listening; steady otherwise.
         Small dolls (<44px) render a static dot. -->
    <span
      v-if="state === 'working' || state === 'thinking' || state === 'listening'"
      class="doll-status-dot"
      data-testid="doll-status-dot"
      aria-hidden="true"
    />

    <!-- error: a gentle offer of help — never an alarm -->
    <span v-if="state === 'error'" class="doll-help">Need a hand?</span>
    <span v-if="state === 'listening'" class="doll-caption">Listening…</span>
    <span v-if="state === 'thinking'" class="doll-caption">Thinking…</span>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import type { CSSProperties } from 'vue'
import { getModeTokens, sharedMotion } from './tokens'
import type { ModeId } from './tokens'

export type DollState =
  | 'idle'
  | 'listening'
  | 'thinking'
  | 'working'
  | 'done'
  | 'error'
  | 'celebrating'

export interface DollCompanionProps {
  /** What the app is doing — drives the doll's expression and motion. */
  state?: DollState
  /** Which mode the doll is dressed for. */
  mode?: ModeId
  /** Rendered size in px (width = height). */
  size?: number
}

const props = withDefaults(defineProps<DollCompanionProps>(), {
  state: 'idle',
  mode: 'home',
  size: 120,
})

const tokens = computed(() => getModeTokens(props.mode))

/** CSS variables: palette follows the mode, never a hard-coded colour. */
const cssVars = computed<CSSProperties>(() => ({
  '--doll-body': tokens.value.doll.body,
  '--doll-blush': tokens.value.doll.blush,
  '--doll-accent': tokens.value.doll.accent,
  '--doll-accent-soft': tokens.value.doll.accentSoft,
  '--doll-bob': tokens.value.motion.dollBob,
  '--doll-breathe': tokens.value.motion.breathe,
  '--doll-easing': tokens.value.motion.easing,
  '--doll-mark-lock': sharedMotion.markLock,
} as CSSProperties))

const dollClasses = computed(() => [
  `doll--${props.state}`,
  `doll--${props.mode}`,
  { 'doll--reduced-motion': reducedMotion.value },
  { 'doll--static': isSmall.value },
])

/** Small dolls (<44px) render a still frame only — no motion, no
 *  breathing dot animation (ref #10 / §6.3). */
const isSmall = computed(() => props.size < 44)

const ariaLabel = computed(() => {
  const stateText: Record<DollState, string> = {
    idle: 'Mallow is resting',
    listening: 'Mallow is listening',
    thinking: 'Mallow is thinking',
    working: 'Mallow is working on it',
    done: 'Mallow finished — all done',
    error: 'Mallow is stuck, but ready to help',
    celebrating: 'Mallow is celebrating',
  }
  return `Marguerite companion, ${tokens.value.label} mode. ${stateText[props.state]}.`
})

/* prefers-reduced-motion: respected in JS (attribute + class, testable)
   and in CSS (the media query below kills the animations). */
const reducedMotion = ref(false)
let mediaQuery: MediaQueryList | null = null
let onChange: ((e: MediaQueryListEvent) => void) | null = null

onMounted(() => {
  if (typeof window === 'undefined' || !window.matchMedia) return
  mediaQuery = window.matchMedia('(prefers-reduced-motion: reduce)')
  reducedMotion.value = mediaQuery.matches
  onChange = (e: MediaQueryListEvent) => {
    reducedMotion.value = e.matches
  }
  mediaQuery.addEventListener('change', onChange)
})

onUnmounted(() => {
  if (mediaQuery && onChange) mediaQuery.removeEventListener('change', onChange)
})
</script>

<style scoped>
.doll {
  display: inline-flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  --doll-body: #fbeed9;
  --doll-blush: #f4a7b8;
  --doll-accent: #e58aa0;
  --doll-accent-soft: #fde3ea;
  --doll-bob: 2.4s;
  --doll-breathe: 2.4s;
  --doll-easing: cubic-bezier(0.34, 1.56, 0.64, 1);
  user-select: none;
}

.doll-svg {
  display: block;
  overflow: visible;
}

.doll-shadow {
  fill: rgba(0, 0, 0, 0.1);
}

.doll-body {
  fill: var(--doll-body);
  stroke: rgba(0, 0, 0, 0.06);
  stroke-width: 1;
}

.ear {
  fill: var(--doll-body);
  stroke: rgba(0, 0, 0, 0.05);
  stroke-width: 1;
  transform-origin: center;
  transform-box: fill-box;
}

.tuft {
  fill: var(--doll-accent-soft);
}

.blush {
  fill: var(--doll-blush);
  opacity: 0.65;
}

.eye {
  fill: #3d2c2e;
  transform-origin: center;
  transform-box: fill-box;
}

.eye-shine {
  fill: #fff;
}

.eye-closed {
  fill: none;
  stroke: #3d2c2e;
  stroke-width: 3;
  stroke-linecap: round;
}

.mouth {
  fill: none;
  stroke: #3d2c2e;
  stroke-width: 3;
  stroke-linecap: round;
}

.mouth-think {
  stroke-width: 2.5;
}

.dot {
  fill: var(--doll-accent);
}

.spark {
  fill: var(--doll-accent);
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
  transition: fill 260ms ease-out, stroke 260ms ease-out;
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
  fill: #fff;
}

.doll-help,
.doll-caption {
  font-size: 12px;
  line-height: 1.4;
  color: #3d2c2e;
  background: var(--doll-accent-soft);
  border: 1px solid rgba(0, 0, 0, 0.06);
  border-radius: 999px;
  padding: 2px 10px;
  white-space: nowrap;
}

/* ---------- states: each one visibly distinct ---------- */

/* idle — slow blink + gentle bob */
.doll--idle .doll-body-group {
  animation: doll-bob var(--doll-breathe) ease-in-out infinite;
}
.doll--idle .eye {
  animation: doll-blink 4.4s ease-in-out infinite;
}

/* listening — ears up + soft pulse */
.doll--listening .doll-body-group {
  animation: doll-pulse 1.8s ease-in-out infinite;
}
.doll--listening .ear-left {
  transform: translateY(-5px) rotate(-8deg);
}
.doll--listening .ear-right {
  transform: translateY(-5px) rotate(8deg);
}
.doll--listening .ear {
  transition: transform 260ms var(--doll-easing);
}

/* thinking — tilted head + drifting dots */
.doll--thinking .doll-body-group {
  transform: rotate(-7deg);
  transform-origin: 100px 110px;
  transition: transform 300ms var(--doll-easing);
}
.doll--thinking .dot {
  animation: doll-drift 1.6s ease-in-out infinite;
}
.doll--thinking .dot-2 {
  animation-delay: 0.2s;
}
.doll--thinking .dot-3 {
  animation-delay: 0.4s;
}

/* working — focused + small progress ring */
.doll--working .eye {
  transform: scaleY(0.75);
}
.doll--working .progress-ring {
  animation: doll-spin 1.6s linear infinite;
}
.doll--working .doll-body-group {
  animation: doll-bob var(--doll-breathe) ease-in-out infinite;
}

/* done — happy bounce + closed-eye smile */
.doll--done .doll-body-group {
  animation: doll-bounce 0.9s var(--doll-easing) infinite;
}

/* error — soft droop, gentle colours, offers help. No alarming colours. */
.doll--error .doll-body-group {
  transform: translateY(4px) rotate(2deg);
  transform-origin: 100px 110px;
  transition: transform 300ms var(--doll-easing);
}
.doll--error .ear-left,
.doll--error .ear-right {
  transform: translateY(3px);
}
.doll--error .eye {
  transform: scaleY(0.7);
}

/* celebrating — tiny hop */
.doll--celebrating .doll-body-group {
  animation: doll-hop 0.7s var(--doll-easing) infinite;
}
.doll--celebrating .spark {
  animation: doll-twinkle 0.9s ease-in-out infinite;
}
.doll--celebrating .spark-2 {
  animation-delay: 0.3s;
}

@keyframes doll-breathe {
  0%, 100% { opacity: 0.45; transform: scale(0.86); }
  50% { opacity: 1; transform: scale(1.12); }
}
@keyframes doll-bob {
  0%, 100% { transform: translateY(0); }
  50% { transform: translateY(-4px); }
}
@keyframes doll-blink {
  0%, 92%, 100% { transform: scaleY(1); }
  95% { transform: scaleY(0.08); }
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
  0%, 100% { transform: translateY(0); }
  50% { transform: translateY(-10px); }
}
@keyframes doll-twinkle {
  0%, 100% { opacity: 0.4; transform: scale(0.85); }
  50% { opacity: 1; transform: scale(1.1); }
}

/* Small dolls (<44px): still frame only (ref #10 / §6.3). */
.doll--static *,
.doll--static *::before,
.doll--static *::after {
  animation: none !important;
  transition: none !important;
}
.doll--static .doll-status-dot {
  opacity: 0.8;
}

/* prefers-reduced-motion: no bobbing, blinking, hopping or spinning. */
@media (prefers-reduced-motion: reduce) {
  .doll *,
  .doll *::before,
  .doll *::after {
    animation: none !important;
    transition: none !important;
  }
  .doll--thinking .doll-body-group,
  .doll--error .doll-body-group {
    transform: none;
  }
}

.doll--reduced-motion *,
.doll--reduced-motion *::before,
.doll--reduced-motion *::after {
  animation: none !important;
  transition: none !important;
}
</style>
