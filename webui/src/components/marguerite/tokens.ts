/**
 * Marguerite — per-mode design tokens.
 *
 * One token set per mode. No two modes share the same accent, background,
 * or typography set — that is the point: Video, Coding, Office and Home
 * must feel like different rooms in the same house, not different skins
 * of the same page.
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
  /** Slow, gentle motion (doll bob, panel entry). */
  slow: string
  easing: string
  /** Doll idle bob duration — deliberately different per mode. */
  dollBob: string
}

export interface ModeTokens {
  id: ModeId
  label: string
  colors: ModeColors
  typography: ModeTypography
  radii: ModeRadii
  spacing: ModeSpacing
  motion: ModeMotion
  /** Doll palette for this mode — cream body is constant, accent changes. */
  doll: {
    body: string
    blush: string
    accent: string
    accentSoft: string
    accessory: string
  }
}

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
      dollBob: '3.2s',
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
      dollBob: '2.6s',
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
      dollBob: '4.2s',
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
      dollBob: '3.8s',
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
    '--mode-accent': t.colors.accent,
    '--mode-ink': t.colors.ink,
    '--mode-muted': t.colors.muted,
    '--font-display': t.typography.display,
    '--font-body': t.typography.body,
    '--font-mono': t.typography.mono,
  }
}
