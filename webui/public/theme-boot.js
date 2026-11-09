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
