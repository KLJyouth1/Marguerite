import type { ThemeManifest } from '../types'

// Expressive skin (Axis B) for the Studio workbench route (/studio).
// Same amber darkroom palette as the Video mode tokens
// (components/marguerite/tokens.ts `video`): dark ground, amber accent,
// dense professional grid. Everything heavy — the token pack + structural
// rules — lives in the co-located skin.css, scoped to
// [data-skin="studio-amber"]; nothing here can touch the operational UI
// outside the routed content area. No fonts: the workbench keeps the
// app's own typefaces, so the skin is a lazy stylesheet only.
const studioAmber: ThemeManifest = {
  id: 'studio-amber',
  name: 'theme.skinStudioAmber',
  kind: 'expressive',
  capabilities: {
    userSelectable: false,
    compatibleGrounds: '*',
    respectsReducedMotion: true,
  },
  skin: {
    variants: ['amber', 'dark'],
    styles: () => import('./skin.css'),
  },
}

export default studioAmber
