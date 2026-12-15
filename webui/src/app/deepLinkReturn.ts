import type { Router } from 'vue-router'

/**
 * Explicit exit for advanced pages that intentionally have no sidebar group.
 *
 * `history.state.back` is only trusted when it names another in-app route.
 * Cold/deep links and cross-site entries must use a real settings destination
 * instead of bare `history.back()`, which could leave Marguerite entirely.
 */
export function returnToDeepLinkParent(router: Router, fallbackPath: string): void {
  const from = router.options.history.state.back
  if (typeof from === 'string' && from.startsWith('/') && !from.startsWith('//')) {
    // A same-origin unknown URL still starts with '/'. Resolve it against the
    // actual matcher and reject the catch-all so Back cannot strand the user
    // on a 404 before the settings fallback gets a chance.
    const resolved = router.resolve(from)
    if (resolved.name !== 'not-found' && resolved.matched.length > 0) {
      void router.back()
      return
    }
  }
  void router.push(fallbackPath)
}
