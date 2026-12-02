import type { ThemeManifest } from '../types'

// Expressive skin (Axis B) for the Task workbench route (/task).
// Same paper + ink-blue palette as the Office mode tokens
// (components/marguerite/tokens.ts `office`): warm paper ground, ink-blue
// accent, roomy serif reading. Token pack + structural rules live in the
// co-located skin.css, scoped to [data-skin="task-ink"]; nothing here can
// touch the operational UI outside the routed content area. No fonts: the
// workbench keeps the app's own typefaces, so the skin is a lazy
// stylesheet only.
const taskInk: ThemeManifest = {
  id: 'task-ink',
  name: 'theme.skinTaskInk',
  kind: 'expressive',
  capabilities: {
    userSelectable: false,
    compatibleGrounds: '*',
    respectsReducedMotion: true,
  },
  skin: {
    variants: ['ink', 'paper'],
    styles: () => import('./skin.css'),
  },
}

export default taskInk
