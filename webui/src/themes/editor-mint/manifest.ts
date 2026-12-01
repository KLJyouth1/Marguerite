import type { ThemeManifest } from '../types'

// Expressive skin (Axis B) for the Editor workbench route (/editor).
// Same deep-slate + mint palette as the Coding mode tokens
// (components/marguerite/tokens.ts `coding`): dark slate ground, mint
// accent, sharp corners, compact density. Token pack + structural rules
// live in the co-located skin.css, scoped to [data-skin="editor-mint"];
// nothing here can touch the operational UI outside the routed content
// area. No fonts: the workbench keeps the app's own typefaces, so the
// skin is a lazy stylesheet only.
const editorMint: ThemeManifest = {
  id: 'editor-mint',
  name: 'theme.skinEditorMint',
  kind: 'expressive',
  capabilities: {
    userSelectable: false,
    compatibleGrounds: '*',
    respectsReducedMotion: true,
  },
  skin: {
    variants: ['mint', 'dark'],
    styles: () => import('./skin.css'),
  },
}

export default editorMint
