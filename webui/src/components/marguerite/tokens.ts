/**
 * Marguerite — per-mode design tokens.
 *
 * One token set per mode. No two modes share the same accent, background,
 * or typography set — that is the point: Video, Coding, Office and Home
 * must feel like different rooms in the same house, not different skins
 * of the same page.
 *
 * Design upgrade (2026-11-30, 7h sprint — staging only, not pushed):
 * applies the 12 reference points from
 * `~/workspace/marguerite-design-ref/MUSE-AI-DESIGN-REF.md` as *shared*
 * interaction language, while each mode keeps its own visual language
 * (amber / mint / ink-blue / blush). Shared language lives in
 * `sharedMotion` / `sharedChat` below; per-mode values never collapse
 * into one look.
 *
 * Pure data. No backend, no Tauri commands, no network, no side effects.
 * Import from `webui/src/design/tokens.ts` once dropped into the webui.
 */

export type ModeId = 'video' | 'coding' | 'office' | 'home'

export interface ModeColors {
  /** App background. */
  background: string
  /** Cards, panels, canvas surface. */
  surface: string
  /** Raised / hover surface. */
  surfaceRaised: string
  /** Primary accent — the mode's signature colour. */
  accent: string
  /** Soft accent wash (chips, highlights, doll accessories). */
  accentSoft: string
  /** Main text. */
  ink: string
  /** Secondary text. */
  muted: string
  /** Borders, dividers, grid lines. */
  border: string
  /** Control boundary (inputs / selects): >= 3:1 against the mode grounds (WCAG 1.4.11). */
  borderStrong: string
  /** Success / ready state. Kept gentle in every mode. */
  success: string
  /** Error / stuck state. Soft, never alarming red. */
  error: string
}

export interface ModeTypography {
  /** Headings / display type. */
  display: string
  /** Body copy. */
  body: string
  /** Timecodes, code, labels. */
  mono: string
  /** Base font size, px. */
  baseSize: number
  /** Heading letter-spacing. */
  headingTracking: string
  /** Body line-height. */
  lineHeight: number
}

export interface ModeRadii {
  small: string
  medium: string
  large: string
  pill: string
}

export interface ModeSpacing {
  xs: string
  sm: string
  md: string
  lg: string
  xl: string
}

export interface ModeMotion {
  /** Fast interaction (hover, focus). */
  fast: string
  /** Standard transition. */
  standard: string
  /** Slow, gentle motion (doll bob, panel entry). Kept per-mode. */
  slow: string
  easing: string
  /**
   * Doll idle bob duration — unified to the shared 2.4s "breathing"
   * rhythm (reference point 4). The per-mode character now lives in
   * `slow` and in the doll's own state animations, not in a different
   * breathing tempo.
   */
  dollBob: string
  /** Shared working-language breath: 2.4s in, 2.4s out, ease-in-out. */
  breathe: string
}

export interface ModeChat {
  /** User bubble: dark in dark modes, ink in light modes. */
  userBubble: string
  userBubbleText: string
  /** Assistant bubble: one shade off the canvas, never a second accent. */
  assistantBubble: string
  assistantBubbleText: string
  /** Bubble corner radius (three corners) and the trailing corner. */
  bubbleRadius: string
  tailRadius: string
}

export interface ModeTokens {
  id: ModeId
  label: string
  colors: ModeColors
  typography: ModeTypography
  radii: ModeRadii
  spacing: ModeSpacing
  motion: ModeMotion
  /** Chat bubbles for this mode — same shape language, mode's own tones. */
  chat: ModeChat
  /** Doll palette for this mode — cream body is constant, accent changes. */
  doll: {
    body: string
    blush: string
    accent: string
    accentSoft: string
    accessory: string
  }
}

/**
 * Shared motion language (reference points 4 / 5.1-#4, #5, #11).
 * One rhythm for "working" everywhere; per-mode `fast` / `standard` /
 * `slow` still differ. All values are plain CSS durations / easings —
 * generic numbers, implemented in Marguerite's own code.
 */
export const sharedMotion = {
  /** Working breath: 2.4s inhale + 2.4s exhale, ease-in-out. */
  breathe: '2.4s',
  /** Spring entry, no overshoot. */
  easingSpring: 'cubic-bezier(0.22, 0.68, 0, 1)',
  /** Decelerating entrance. */
  easingDecelerate: 'cubic-bezier(0.16, 1, 0.3, 1)',
  /** Screen-action mark locks onto its target. */
  markLock: '220ms',
  /** Floating capsule slides in / out. */
  capsuleIn: '320ms',
  capsuleOut: '220ms',
  /** Action marks fade out after the action. */
  markFade: '1.6s',
  /** Working glow goes out when the round ends. */
  glowOff: '400ms',
  /** Quick micro-interaction. */
  micro: '150ms',
  /** Slow reveal. */
  reveal: '500ms',
} as const

/**
 * Shared chat shape language (reference point 1): asymmetric bubble
 * corners — three corners round, the trailing corner small — so speaker
 * is readable by shape, not colour alone. Colours stay per-mode (see
 * `ModeChat`); only the radii are shared.
 */
export const sharedChat = {
  bubbleRadius: '20px',
  tailRadius: '6px',
  /** Assistant message line-height for long replies. */
  bodyLineHeight: 1.6,
  /** Message gap: breathing room between bubbles. */
  messageGap: '20px',
} as const

/**
 * Shared surface language (reference points 5 / 3.3 / 3.4):
 * hairline dividers, whisper shadows, frosted-glass composer.
 * Colours are NOT shared — each mode supplies its own surface tones.
 */
export const sharedSurfaces = {
  /** Hairline divider / card edge. */
  hairline: '0.5px',
  /** Whisper shadows, lightest → deepest. No shadow shouts. */
  shadowCard: '0 2px 8px rgba(0, 0, 0, 0.08)',
  shadowPopover: '0 8px 24px rgba(0, 0, 0, 0.12)',
  shadowFloat: '0 16px 48px rgba(0, 0, 0, 0.16)',
  /** Frosted glass: ~72% opaque + 20px blur + 180% saturation. */
  glassBlur: '20px',
  glassSaturate: '180%',
} as const

/**
 * Accent discipline (reference point 12): the mode accent covers at
 * most ~5% of the picture and only ever marks interactive elements
 * (send key, active state, primary button, focus border) — never large
 * fills or decoration.
 */
export const accentBudget = {
  maxShare: '5%',
  rule: 'Accent only on interactive elements: send key, active state, primary action, focus border.',
} as const

const spacing: ModeSpacing = { xs: '4px', sm: '8px', md: '16px', lg: '24px', xl: '40px' }

export const modeTokens: Record<ModeId, ModeTokens> = {
  video: {
    id: 'video',
    label: 'Video',
    colors: {
      background: '#171310',
      surface: '#221c17',
      surfaceRaised: '#2e261f',
      accent: '#f5a524',
      accentSoft: 'rgba(245, 165, 36, 0.16)',
      ink: '#f7efe4',
      muted: '#b8a894',
      border: 'rgba(247, 239, 228, 0.14)',
      borderStrong: '#77726b',
      success: '#7fb069',
      error: '#d98a7a',
    },
    typography: {
      display: '"Archivo", "Inter", system-ui, sans-serif',
      body: '"Inter", system-ui, sans-serif',
      mono: '"JetBrains Mono", ui-monospace, "SF Mono", monospace',
      baseSize: 14,
      headingTracking: '0.08em',
      lineHeight: 1.5,
    },
    radii: { small: '4px', medium: '6px', large: '10px', pill: '999px' },
    spacing,
    motion: {
      fast: '120ms',
      standard: '220ms',
      slow: '520ms',
      easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
      dollBob: '2.4s',
      breathe: '2.4s',
    },
    chat: {
      userBubble: '#f7efe4',
      userBubbleText: '#171310',
      assistantBubble: '#2e261f',
      assistantBubbleText: '#f7efe4',
      bubbleRadius: '20px',
      tailRadius: '6px',
    },
    doll: {
      body: '#f6e3c8',
      blush: '#f2a594',
      accent: '#f5a524',
      accentSoft: '#fde9c2',
      accessory: '#f5a524',
    },
  },
  coding: {
    id: 'coding',
    label: 'Coding',
    colors: {
      background: '#0e1a1c',
      surface: '#142527',
      surfaceRaised: '#1b3235',
      accent: '#34d399',
      accentSoft: 'rgba(52, 211, 153, 0.14)',
      ink: '#e6f4ee',
      muted: '#8fb3a6',
      border: 'rgba(230, 244, 238, 0.12)',
      borderStrong: '#6f7c7b',
      success: '#34d399',
      error: '#e0a08a',
    },
    typography: {
      display: '"JetBrains Mono", ui-monospace, "SF Mono", monospace',
      body: '"JetBrains Mono", ui-monospace, "SF Mono", monospace',
      mono: '"JetBrains Mono", ui-monospace, "SF Mono", monospace',
      baseSize: 13,
      headingTracking: '0.02em',
      lineHeight: 1.55,
    },
    radii: { small: '2px', medium: '4px', large: '6px', pill: '999px' },
    spacing,
    motion: {
      fast: '90ms',
      standard: '160ms',
      slow: '380ms',
      easing: 'cubic-bezier(0.4, 0, 0.2, 1)',
      dollBob: '2.4s',
      breathe: '2.4s',
    },
    chat: {
      userBubble: '#e6f4ee',
      userBubbleText: '#0e1a1c',
      assistantBubble: '#1b3235',
      assistantBubbleText: '#e6f4ee',
      bubbleRadius: '18px',
      tailRadius: '6px',
    },
    doll: {
      body: '#eef3e8',
      blush: '#a8d8b9',
      accent: '#34d399',
      accentSoft: '#c8f0dc',
      accessory: '#34d399',
    },
  },
  office: {
    id: 'office',
    label: 'Office',
    colors: {
      background: '#fdf8ef',
      surface: '#ffffff',
      surfaceRaised: '#f6efe0',
      accent: '#1e4fa3',
      accentSoft: 'rgba(30, 79, 163, 0.10)',
      ink: '#1d2433',
      muted: '#667085',
      border: 'rgba(29, 36, 51, 0.12)',
      borderStrong: '#86888b',
      success: '#2e7d5b',
      error: '#b07a5e',
    },
    typography: {
      display: '"Source Serif 4", Georgia, "Times New Roman", serif',
      body: '"Source Serif 4", Georgia, serif',
      mono: '"IBM Plex Mono", ui-monospace, monospace',
      baseSize: 15,
      headingTracking: '0.01em',
      lineHeight: 1.65,
    },
    radii: { small: '2px', medium: '6px', large: '12px', pill: '999px' },
    spacing,
    motion: {
      fast: '140ms',
      standard: '260ms',
      slow: '600ms',
      easing: 'cubic-bezier(0.25, 0.8, 0.25, 1)',
      dollBob: '2.4s',
      breathe: '2.4s',
    },
    chat: {
      userBubble: '#1d2433',
      userBubbleText: '#fdf8ef',
      assistantBubble: '#f6efe0',
      assistantBubbleText: '#1d2433',
      bubbleRadius: '20px',
      tailRadius: '6px',
    },
    doll: {
      body: '#f9ead6',
      blush: '#e8a2a2',
      accent: '#1e4fa3',
      accentSoft: '#dbe6f7',
      accessory: '#1e4fa3',
    },
  },
  home: {
    id: 'home',
    label: 'Home',
    colors: {
      background: '#fff6ec',
      surface: '#fffdf8',
      surfaceRaised: '#ffedd6',
      accent: '#e58aa0',
      accentSoft: 'rgba(229, 138, 160, 0.16)',
      ink: '#3d2c2e',
      muted: '#9a7d7a',
      border: 'rgba(61, 44, 46, 0.10)',
      borderStrong: '#928582',
      success: '#7fb069',
      error: '#c98a6b',
    },
    typography: {
      display: '"Quicksand", "Nunito", system-ui, sans-serif',
      body: '"Nunito", system-ui, sans-serif',
      mono: '"Nunito", system-ui, sans-serif',
      baseSize: 15,
      headingTracking: '0em',
      lineHeight: 1.6,
    },
    radii: { small: '8px', medium: '14px', large: '22px', pill: '999px' },
    spacing,
    motion: {
      fast: '160ms',
      standard: '300ms',
      slow: '700ms',
      easing: 'cubic-bezier(0.34, 1.56, 0.64, 1)',
      dollBob: '2.4s',
      breathe: '2.4s',
    },
    chat: {
      userBubble: '#3d2c2e',
      userBubbleText: '#fff6ec',
      assistantBubble: '#ffedd6',
      assistantBubbleText: '#3d2c2e',
      bubbleRadius: '22px',
      tailRadius: '6px',
    },
    doll: {
      body: '#fbeed9',
      blush: '#f4a7b8',
      accent: '#e58aa0',
      accentSoft: '#fde3ea',
      accessory: '#e58aa0',
    },
  },
}

export const modeIds: ModeId[] = ['video', 'coding', 'office', 'home']

export function getModeTokens(mode: ModeId): ModeTokens {
  return modeTokens[mode]
}

export function isModeId(value: string): value is ModeId {
  return (modeIds as string[]).includes(value)
}

/** CSS custom properties for a mode, for `:style` bindings / theming. */
export function modeCssVars(mode: ModeId): Record<string, string> {
  const t = modeTokens[mode]
  return {
    '--mode-bg': t.colors.background,
    '--mode-surface': t.colors.surface,
    '--mode-surface-raised': t.colors.surfaceRaised,
    '--mode-accent': t.colors.accent,
    '--mode-accent-soft': t.colors.accentSoft,
    '--mode-ink': t.colors.ink,
    '--mode-muted': t.colors.muted,
    '--mode-border': t.colors.border,
    '--mode-border-strong': t.colors.borderStrong,
    '--mode-success': t.colors.success,
    '--mode-error': t.colors.error,
    '--mode-breathe': t.motion.breathe,
    '--mode-easing-spring': sharedMotion.easingSpring,
    '--mode-easing-decelerate': sharedMotion.easingDecelerate,
    '--mode-bubble-radius': t.chat.bubbleRadius,
    '--mode-bubble-tail': t.chat.tailRadius,
    '--mode-user-bubble': t.chat.userBubble,
    '--mode-user-bubble-text': t.chat.userBubbleText,
    '--mode-assistant-bubble': t.chat.assistantBubble,
    '--mode-assistant-bubble-text': t.chat.assistantBubbleText,
    '--font-display': t.typography.display,
    '--font-body': t.typography.body,
    '--font-mono': t.typography.mono,
  }
}
