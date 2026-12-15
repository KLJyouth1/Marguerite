(function () {
  try {
    var t = localStorage.getItem('marguerite-theme') || localStorage.getItem('opensquilla-theme')
    // Keep in sync with LEGACY_THEME_IDS in src/themes/registry.ts.
    var legacy = { nord: 'arctic', phosphor: 'crt-green' }
    if (t && legacy[t]) t = legacy[t]
    if (!t || t === 'system') {
      t = window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
    }
    document.documentElement.setAttribute('data-theme', t)
  } catch (e) {
    // Private mode or disabled storage keeps the :root default.
  }
  try {
    var surfaceEffects = localStorage.getItem('marguerite.surfaceEffects')
    if (surfaceEffects !== 'reduced') surfaceEffects = 'full'
    document.documentElement.setAttribute('data-surface-effects', surfaceEffects)
  } catch (e) {
    document.documentElement.setAttribute('data-surface-effects', 'full')
  }
  try {
    var motionMode = localStorage.getItem('marguerite.motionMode')
    document.documentElement.setAttribute('data-motion', motionMode === 'reduced' ? 'reduced' : 'full')
  } catch (e) {
    document.documentElement.setAttribute('data-motion', 'full')
  }
  try {
    var b = localStorage.getItem('marguerite-boot-animation')
    if (b !== 'off' && b !== 'minimal' && b !== 'full') b = 'full'
    if (b === 'full' && window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      b = 'minimal'
    }
    document.documentElement.setAttribute('data-boot', b)
  } catch (e) {
    document.documentElement.setAttribute('data-boot', 'minimal')
  }
})()
