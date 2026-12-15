// 设置面板里的「当前会话」解析：URL 的 ?session= 优先，其次最近一次聊天
// 写入 localStorage 的活动会话（`useChatSessionRoute` 的持久化槽）。
//
// 为什么需要它：设置弹层会导航到 /settings，URL 里不再带 session；如果只读
// route.query，面板会永远显示「未绑定会话」。localStorage 槽是聊天页真实写入
// 的同一份数据，不是伪造的兜底。用户也可以手工输入会话键覆盖它。

import { computed, ref } from 'vue'
import { useRoute } from 'vue-router'

const ACTIVE_SESSION_STORAGE_KEY = 'Marguerite_active_session'

function readStoredSessionKey(): string {
  try {
    return (localStorage.getItem(ACTIVE_SESSION_STORAGE_KEY) || '').trim()
  } catch (error) {
    console.warn('[sessionRefs] localStorage unavailable', error)
    return ''
  }
}

export function useSessionSpaceKey() {
  const route = useRoute()
  const manualKey = ref('')
  const storedKey = ref(readStoredSessionKey())

  const routeKey = computed(() => {
    const value = route?.query?.session
    return typeof value === 'string' ? value.trim() : ''
  })
  const derivedKey = computed(() => routeKey.value || storedKey.value)
  const sessionKey = computed(() => manualKey.value.trim() || derivedKey.value)
  const hasSession = computed(() => sessionKey.value.length > 0)

  /** 重新读取活动会话槽（用户可能刚在另一个标签页切过会话）。 */
  function refreshStoredKey(): void {
    storedKey.value = readStoredSessionKey()
  }

  return { manualKey, sessionKey, derivedKey, hasSession, refreshStoredKey }
}
