import type { Router } from 'vue-router'
import { getTauriInvoke } from '@/utils/tauriBridge'
import { useToasts } from '@/composables/useToasts'
import { errorDetail } from '@/lib/describeError'
import i18n from '@/i18n'

const MALLOW_PET_ROUTE = '/mallow-pet'

/**
 * CompanionPanel navigation owner for the main window.
 *
 * `/mallow-pet` is a separate, shell-less Tauri window route. Pushing it in the
 * main window would hide the normal chrome and leave users without a reliable
 * exit, so the desktop shell must show the native window instead. In a plain
 * browser there is no native window: use the ordinary `/pet` page with full
 * chrome. Native failures stay visible and never report successful navigation.
 */
export async function handleCompanionNavigate(
  route: string,
  router: Router,
  notify?: (message: string, options: { tone: 'danger' }) => void,
): Promise<void> {
  if (route !== MALLOW_PET_ROUTE) {
    await router.push(route)
    return
  }

  const invoke = getTauriInvoke()
  if (!invoke) {
    await router.push('/pet')
    return
  }

  try {
    await invoke('mallow_pet_show')
  } catch (error) {
    const message = i18n.global.t('companion.openMallowFailed', {
      error: errorDetail(error),
    })
    if (notify) {
      notify(message, { tone: 'danger' })
    } else {
      // App always injects its toast owner. Keep the fallback for isolated
      // callers/tests instead of swallowing a native failure.
      useToasts().pushToast(message, { tone: 'danger' })
    }
  }
}
